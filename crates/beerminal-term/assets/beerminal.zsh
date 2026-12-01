# Beerminal shell integration for zsh.
#
# Tells the terminal when a prompt starts and when a command starts and ends,
# by printing marks of the form  ESC ] 7717 ; <nonce> ; <event> ; key=value BEL
# The nonce is a per-session secret: the terminal ignores marks without it, so
# the output of a program cannot fake them.

[[ -n "${__beerminal_nonce:-}" || -z "${BEERMINAL_NONCE:-}" ]] && return

# Keep the nonce in a shell variable and out of the environment, so the
# programs you run do not inherit it.
typeset -g __beerminal_nonce="$BEERMINAL_NONCE"
typeset -g __beerminal_running=
unset BEERMINAL_NONCE BEERMINAL_ZSH_INTEGRATION

# Percent-encodes the characters that would break a mark; result in REPLY.
__beerminal_encode() {
    local value="$1"
    value="${value//\%/%25}"
    value="${value//;/%3B}"
    value="${value//$'\n'/%0A}"
    value="${value//$'\t'/%09}"
    value="${value//[[:cntrl:]]/}"
    REPLY="$value"
}

__beerminal_mark() {
    builtin printf '\e]7717;%s;%s\a' "$__beerminal_nonce" "$1"
}

__beerminal_precmd() {
    local exit_code=$?
    if [[ -n "$__beerminal_running" ]]; then
        __beerminal_mark "command-end;status=$exit_code"
        __beerminal_running=
    fi
    local cwd user host
    __beerminal_encode "$PWD"; cwd="$REPLY"
    __beerminal_encode "$USER"; user="$REPLY"
    __beerminal_encode "$HOST"; host="$REPLY"
    local histfile
    __beerminal_encode "${HISTFILE:-}"; histfile="$REPLY"
    local home
    __beerminal_encode "$HOME"; home="$REPLY"
    __beerminal_mark "context;cwd=$cwd;user=$user;host=$host;shell=zsh;histfile=$histfile;home=$home"
    __beerminal_names
    __beerminal_mark "prompt-start"
}

# Tells the terminal which names are valid commands (aliases, functions,
# builtins, reserved words and programs in PATH) and which variables exist,
# but only when the sets change: a cheap signature is compared on every prompt.
__beerminal_names() {
    local signature="${#aliases}:${#functions}:${#commands}:${#parameters}:$PATH"
    [[ "$signature" == "$__beerminal_names_signature" ]] && return
    typeset -g __beerminal_names_signature="$signature"
    # Functions starting with "_" are completion helpers, not commands.
    local -a public_functions
    public_functions=(${(k)functions:#_*})
    local names="${(kj: :)aliases} ${(j: :)public_functions} ${(kj: :)builtins} ${(j: :)reswords} ${(kj: :)commands}"
    # Variables, without the shell's internal ones and ours.
    local -a variables
    variables=(${(k)parameters:#(_*|[0-9]*|[^a-zA-Z]*)})
    __beerminal_encode "$names"; names="$REPLY"
    __beerminal_encode "${(j: :)variables}"
    __beerminal_mark "names;list=$names;vars=$REPLY"
}

# Answers a question about files. The terminal asks by typing a key sequence
# bound to this widget, followed by "<id>;<ls|cat|tail>;<path>" and a record
# separator; the answer goes back as a mark. Nothing is shown or executed:
# the path is only listed or read, never evaluated.
__beerminal_query() {
    setopt localoptions extendedglob globdots noshwordsplit
    local request= char
    while builtin read -k 1 char; do
        [[ "$char" == $'\x1e' ]] && break
        request+="$char"
        (( ${#request} > 8192 )) && return
    done
    local id="${request%%;*}" rest="${request#*;}"
    local operation="${rest%%;*}" target="${rest#*;}"
    [[ "$id" == <-> ]] || return
    target="${target//(#b)%([0-9A-F][0-9A-F])/${(#):-$((16#${match[1]}))}}"

    local data= ok=0
    case "$operation" in
        ls)
            if [[ -d "$target" ]]; then
                # Directories (following links) are marked with a trailing slash.
                local -a dirs files
                dirs=("$target"/*(N-/[1,2000]))
                files=("$target"/*(N^-/[1,2000]))
                # Keep only the names. This must happen outside quotes: inside
                # them zsh would join the list before taking the last component.
                dirs=(${dirs:t})
                files=(${files:t})
                (( ${#dirs} )) && data="${(pj:/\n:)dirs}/"$'\n'
                data+="${(pj:\n:)files}"
                ok=1
            fi
            ;;
        cat)
            local -a size
            if [[ -f "$target" && -r "$target" ]] &&
                zstat -A size +size -- "$target" 2>/dev/null && (( size[1] <= 262144 )); then
                data="$(<"$target")"
                ok=1
            fi
            ;;
        tail)
            # The end of a file that may be large (the shell's history).
            if [[ -f "$target" && -r "$target" ]]; then
                data="$(command tail -c 131072 -- "$target" 2>/dev/null)" && ok=1
            fi
            ;;
    esac
    __beerminal_encode "$data"
    __beerminal_mark "reply;id=$id;ok=$ok;data=$REPLY"
}

# Runs when the line editor starts, that is, once the prompt is on screen.
__beerminal_line_init() {
    __beerminal_mark "prompt-end"
}

__beerminal_preexec() {
    __beerminal_encode "${1[1,2000]}"
    __beerminal_mark "command-start;cmd=$REPLY"
    __beerminal_running=1
}

# Installed at the first prompt, after your .zshrc has run, so that nothing
# configured there removes the hooks and ours sees the real exit status first.
__beerminal_install() {
    precmd_functions=(${precmd_functions:#__beerminal_install})
    precmd_functions=(__beerminal_precmd ${precmd_functions:#__beerminal_precmd})
    preexec_functions=(${preexec_functions:#__beerminal_preexec} __beerminal_preexec)
    zmodload -F zsh/parameter p:aliases p:functions p:builtins p:reswords p:commands p:parameters 2>/dev/null
    zmodload -F zsh/stat b:zstat 2>/dev/null
    zle -N __beerminal_query
    local keymap
    for keymap in emacs viins vicmd; do
        bindkey -M "$keymap" '\e[7717~' __beerminal_query
    done
    if autoload -Uz add-zle-hook-widget 2>/dev/null; then
        add-zle-hook-widget line-init __beerminal_line_init
    fi
    __beerminal_precmd
}

typeset -ga precmd_functions preexec_functions
precmd_functions+=(__beerminal_install)

# On the local machine only: wrap ssh so remote shells can be integrated too.
if [[ -n "${BEERMINAL_INTEGRATION_DIR:-}" && -r "$BEERMINAL_INTEGRATION_DIR/beerminal-ssh.sh" ]]; then
    typeset -g __beerminal_dir="$BEERMINAL_INTEGRATION_DIR"
    builtin source "$__beerminal_dir/beerminal-ssh.sh"
fi
unset BEERMINAL_INTEGRATION_DIR
