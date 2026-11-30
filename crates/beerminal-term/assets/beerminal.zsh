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
    __beerminal_mark "context;cwd=$cwd;user=$user;host=$host;shell=zsh;histfile=$histfile"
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
    if autoload -Uz add-zle-hook-widget 2>/dev/null; then
        add-zle-hook-widget line-init __beerminal_line_init
    fi
    __beerminal_precmd
}

typeset -ga precmd_functions preexec_functions
precmd_functions+=(__beerminal_install)
