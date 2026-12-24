# Beerminal shell integration for bash (3.2 or newer).
#
# Tells the terminal when a prompt starts and ends and when a command starts
# and ends, by printing marks of the form
#     ESC ] 7717 ; <nonce> ; <event> ; key=value BEL
# The nonce is a per-session secret: the terminal ignores marks without it, so
# the output of a program cannot fake them.

[ -n "${__beerminal_nonce:-}" ] && return
[ -z "${BEERMINAL_NONCE:-}" ] && return

# Keep the nonce in a shell variable and out of the environment, so the
# programs you run do not inherit it.
__beerminal_nonce=$BEERMINAL_NONCE
unset BEERMINAL_NONCE BEERMINAL_BASH_INTEGRATION
# The "prompt drawn" mark, as the bytes the terminal reads.
__beerminal_prompt_end=$'\033]7717;'"$__beerminal_nonce"$';prompt-end\007'
__beerminal_running=
__beerminal_at_prompt=
__beerminal_last_history=
__beerminal_names_signature=
__beerminal_entry_number=
__beerminal_entry_command=

# Percent-encodes the characters that would break a mark; result in REPLY.
__beerminal_encode() {
    local value=$1
    value=${value//\%/%25}
    value=${value//;/%3B}
    value=${value//$'\n'/%0A}
    value=${value//$'\t'/%09}
    value=${value//[[:cntrl:]]/}
    REPLY=$value
}

# Encodes standard input line by line, joined by encoded newlines; result in
# REPLY. Text with many lines is never encoded in one piece, which old
# versions of bash do very slowly.
__beerminal_encode_lines() {
    local line encoded=
    while IFS= read -r line || [ -n "$line" ]; do
        __beerminal_encode "$line"
        encoded+=$REPLY%0A
    done
    REPLY=${encoded%\%0A}
}

__beerminal_mark() {
    builtin printf '\033]7717;%s;%s\007' "$__beerminal_nonce" "$1"
}

# Tells the terminal which names are commands and which variables exist, but
# only when they change: a cheap signature is compared on every prompt.
__beerminal_names() {
    local aliases functions signature
    aliases=$(compgen -a)
    functions=$(compgen -A function)
    signature="${#aliases}:${#functions}:$PATH"
    [ "$signature" = "$__beerminal_names_signature" ] && return
    __beerminal_names_signature=$signature
    local names variables
    # Joined by "tr": bash 3.2 takes many seconds to replace thousands of
    # newlines in a long string when the locale is UTF-8.
    names=$(compgen -c | LC_ALL=C command tr '\n' ' ')
    variables=$(compgen -v | LC_ALL=C command tr '\n' ' ')
    __beerminal_encode "$names"; names=$REPLY
    __beerminal_encode "$variables"
    __beerminal_mark "names;list=$names;vars=$REPLY"
}

# Reads the newest history entry ("  123  command") into
# __beerminal_entry_number and __beerminal_entry_command.
__beerminal_read_history() {
    local entry
    entry=$(HISTTIMEFORMAT='' builtin history 1)
    entry=${entry#"${entry%%[![:space:]]*}"}
    __beerminal_entry_number=${entry%%[[:space:]]*}
    entry=${entry#"$__beerminal_entry_number"}
    __beerminal_entry_command=${entry#"${entry%%[![:space:]]*}"}
}

# Runs first in PROMPT_COMMAND, so it sees the real exit status.
__beerminal_precmd() {
    local exit_code=$?
    __beerminal_at_prompt=
    if [ -z "$__beerminal_running" ]; then
        # bash does not announce a command that is only a subshell, such as
        # "(exit 1)". A new history entry shows that one ran: report it now.
        __beerminal_read_history
        if [ -n "$__beerminal_last_history" ] && [ "$__beerminal_entry_number" != "$__beerminal_last_history" ]; then
            __beerminal_encode "${__beerminal_entry_command:0:2000}"
            __beerminal_mark "command-start;cmd=$REPLY"
            __beerminal_running=1
        fi
        __beerminal_last_history=$__beerminal_entry_number
    fi
    if [ -n "$__beerminal_running" ]; then
        __beerminal_mark "command-end;status=$exit_code"
        __beerminal_running=
    fi
    local cwd user host
    __beerminal_encode "$PWD"; cwd=$REPLY
    __beerminal_encode "${USER:-}"; user=$REPLY
    __beerminal_encode "${HOSTNAME:-}"; host=$REPLY
    local histfile
    __beerminal_encode "${HISTFILE:-}"; histfile=$REPLY
    __beerminal_encode "${HOME:-}"
    __beerminal_mark "context;cwd=$cwd;user=$user;host=$host;shell=bash;histfile=$histfile;home=$REPLY"
    __beerminal_names
    __beerminal_mark "prompt-start"
    return $exit_code
}

# Runs last in PROMPT_COMMAND: attaches the "prompt drawn" mark to the prompt
# (prompt tools may have rebuilt PS1) and arms the command detector.
__beerminal_prompt_done() {
    local exit_code=$?
    # PS1 only names the variable that holds the mark: a PS1 that is exported
    # takes no nonce with it to the programs you run. Without promptvars a
    # prompt cannot name variables, and the mark goes in it as it is.
    local marker='\[${__beerminal_prompt_end}\]'
    shopt -q promptvars || marker='\[\033]7717;'"$__beerminal_nonce"';prompt-end\007\]'
    PS1=${PS1//"$marker"/}$marker
    __beerminal_at_prompt=1
    return $exit_code
}

# The DEBUG trap fires before every simple command; only the first one after
# a prompt marks the start of what the user ran.
__beerminal_debug() {
    [ -n "$__beerminal_at_prompt" ] || return
    [ -n "${COMP_LINE:-}" ] && return
    case "$BASH_COMMAND" in
        __beerminal_*) return ;;
    esac
    __beerminal_at_prompt=

    __beerminal_read_history
    local command=$__beerminal_entry_command
    if [ "$__beerminal_entry_number" = "$__beerminal_last_history" ] || [ -z "$command" ]; then
        # Not added to the history (for example, it started with a space):
        # report it with a leading space so the terminal does not store it either.
        command=" $BASH_COMMAND"
    fi
    __beerminal_last_history=$__beerminal_entry_number

    __beerminal_encode "${command:0:2000}"
    __beerminal_mark "command-start;cmd=$REPLY"
    __beerminal_running=1
}

# Answers a question about files. The terminal asks by typing a key sequence
# bound to this function, followed by "<id>;<ls|cat|tail>;<path>" and a record
# separator; the answer goes back as a mark. Nothing is shown or executed:
# the path is only listed or read, never evaluated.
__beerminal_query() {
    local request= id rest operation target data= ok=0
    IFS= read -r -s -d $'\036' -n 8192 request || return
    id=${request%%;*}
    rest=${request#*;}
    operation=${rest%%;*}
    target=${rest#*;}
    case $id in
        '' | *[!0-9]*) return ;;
    esac
    builtin printf -v target '%b' "${target//\%/\\x}"

    case $operation in
        ls)
            if [ -d "$target" ]; then
                # Directories (following links) are marked with a trailing slash.
                local entry name count=0
                for entry in "$target"/* "$target"/.[!.]* "$target"/..?*; do
                    [ -e "$entry" ] || [ -L "$entry" ] || continue
                    name=${entry##*/}
                    [ -d "$entry" ] && name=$name/
                    __beerminal_encode "$name"
                    data+=$REPLY%0A
                    count=$((count + 1))
                    [ "$count" -ge 2000 ] && break
                done
                ok=1
            fi
            ;;
        cat)
            if [ -f "$target" ] && [ -r "$target" ]; then
                local size
                size=$(command wc -c < "$target")
                if [ "${size//[[:space:]]/}" -le 262144 ]; then
                    __beerminal_encode_lines < "$target"
                    data=$REPLY
                    ok=1
                fi
            fi
            ;;
        tail)
            # The end of a file that may be large (the shell's history).
            if [ -f "$target" ] && [ -r "$target" ]; then
                __beerminal_encode_lines < <(command tail -c 131072 -- "$target" 2>/dev/null)
                data=$REPLY
                ok=1
            fi
            ;;
    esac
    # Each branch left `data` already encoded.
    __beerminal_mark "reply;id=$id;ok=$ok;data=$data"
}
# Old versions of bash (3.2, still shipped by macOS) cannot attach a function
# to a long key sequence, so the sequence is first mapped to a two-key one.
bind -x '"\C-x\C-^": __beerminal_query' 2>/dev/null
bind '"\e[7717~": "\C-x\C-^"' 2>/dev/null

# Install: our pieces go first and last in PROMPT_COMMAND, keeping yours in between.
__beerminal_existing=${PROMPT_COMMAND:-}
__beerminal_existing=${__beerminal_existing%"${__beerminal_existing##*[![:space:];]}"}
PROMPT_COMMAND="__beerminal_precmd${__beerminal_existing:+; $__beerminal_existing}; __beerminal_prompt_done"
unset __beerminal_existing
trap '__beerminal_debug' DEBUG

# On the local machine only: wrap ssh so remote shells can be integrated too.
if [ -n "${BEERMINAL_INTEGRATION_DIR:-}" ] && [ -r "$BEERMINAL_INTEGRATION_DIR/beerminal-ssh.sh" ]; then
    __beerminal_dir=$BEERMINAL_INTEGRATION_DIR
    . "$__beerminal_dir/beerminal-ssh.sh"
fi
unset BEERMINAL_INTEGRATION_DIR
