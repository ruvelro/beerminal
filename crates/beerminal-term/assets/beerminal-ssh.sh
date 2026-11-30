# Beerminal: integration of remote shells reached with ssh.
#
# Sourced by the zsh and bash integrations on the local machine only. It wraps
# "ssh" so that an interactive connection can load the integration in the
# remote shell too. Nothing is installed on the server: the scripts travel in
# the connection's command and are evaluated in memory.

# Succeeds if "ssh ARGS" opens an interactive shell, leaving the destination
# in REPLY. Fails for anything else (a remote command, -N, -W, port forwards
# only...), which is then left completely alone.
__beerminal_ssh_destination() {
    local arg rest destination=
    while [ $# -gt 0 ]; do
        arg=$1
        shift
        case $arg in
            -*)
                rest=${arg#-}
                while [ -n "$rest" ]; do
                    case $rest in
                        [NTWfGVQsO]*)
                            return 1
                            ;;
                        [BbcDEeFIiJLlmoPpRSw]*)
                            # An option with a value: attached, or the next argument.
                            if [ ${#rest} -eq 1 ] && [ $# -gt 0 ]; then
                                shift
                            fi
                            rest=
                            ;;
                        *)
                            rest=${rest#?}
                            ;;
                    esac
                done
                ;;
            *)
                # A second plain argument is a command to run remotely.
                [ -n "$destination" ] && return 1
                destination=$arg
                ;;
        esac
    done
    [ -n "$destination" ] || return 1
    REPLY=$destination
}

ssh() {
    if ! [ -t 0 ] || ! [ -t 1 ] || ! __beerminal_ssh_destination "$@"; then
        command ssh "$@"
        return
    fi

    # Ask the terminal. It answers on the keyboard channel with a fresh secret
    # for the remote shell, or "-" to connect without integration. Echo is
    # turned off first so the answer never shows on screen.
    local nonce= payload=
    command stty -echo 2>/dev/null
    __beerminal_encode "$REPLY"
    __beerminal_mark "remote-request;dest=$REPLY"
    IFS= read -r -t 120 nonce
    command stty echo 2>/dev/null

    case $nonce in
        '' | *[!0-9a-f]*)
            command ssh "$@"
            return
            ;;
    esac

    payload=$({
        builtin printf 'BEERMINAL_NONCE=%s; export BEERMINAL_NONCE\n' "$nonce"
        command cat "$__beerminal_dir/remote-bootstrap.sh"
    } | command base64 | command tr -d '\n')
    if [ -z "$payload" ]; then
        command ssh "$@"
        return
    fi

    # The remote login shell may be anything (even fish or csh), so the command
    # it receives is a single plain word list that hands over to sh.
    command ssh -t "$@" "exec sh -c 'b=$payload; d() { printf %s \"\$b\" | base64 -d 2>/dev/null || printf %s \"\$b\" | base64 -D 2>/dev/null || printf %s \"\$b\" | openssl base64 -d -A; }; eval \"\$(d)\"'"
}
