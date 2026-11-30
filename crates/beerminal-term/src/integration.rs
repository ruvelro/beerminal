//! Shell integration: the scripts and the environment that loads them.

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use beerminal_core::shell::SessionNonce;

const ZSH_BOOTSTRAP: &str = include_str!("../assets/zshenv");
const ZSH_INTEGRATION: &str = include_str!("../assets/beerminal.zsh");
const BASH_BOOTSTRAP: &str = include_str!("../assets/bashrc");
const BASH_INTEGRATION: &str = include_str!("../assets/beerminal.bash");
const ZSH_BOOTSTRAP_NAME: &str = ".zshenv";
const ZSH_INTEGRATION_NAME: &str = "beerminal.zsh";
const BASH_BOOTSTRAP_NAME: &str = "bashrc";
const BASH_INTEGRATION_NAME: &str = "beerminal.bash";
const SSH_WRAPPER: &str = include_str!("../assets/beerminal-ssh.sh");
const SSH_WRAPPER_NAME: &str = "beerminal-ssh.sh";
const REMOTE_BOOTSTRAP_NAME: &str = "remote-bootstrap.sh";

/// The shells Beerminal can integrate with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShellKind {
    Zsh,
    Bash,
}

impl ShellKind {
    /// The kind of shell `program` is, if it is one we integrate with.
    pub(crate) fn of(program: &str) -> Option<Self> {
        match program.rsplit('/').next()? {
            "zsh" => Some(Self::Zsh),
            "bash" => Some(Self::Bash),
            _ => None,
        }
    }
}

/// The files (name, contents) that must exist in the integration directory.
#[must_use]
pub fn integration_files() -> Vec<(&'static str, String)> {
    vec![
        (ZSH_BOOTSTRAP_NAME, ZSH_BOOTSTRAP.to_owned()),
        (ZSH_INTEGRATION_NAME, ZSH_INTEGRATION.to_owned()),
        (BASH_BOOTSTRAP_NAME, BASH_BOOTSTRAP.to_owned()),
        (BASH_INTEGRATION_NAME, BASH_INTEGRATION.to_owned()),
        (SSH_WRAPPER_NAME, SSH_WRAPPER.to_owned()),
        (REMOTE_BOOTSTRAP_NAME, remote_bootstrap()),
    ]
}

/// The script a remote machine runs to start its shell with the integration.
///
/// It is plain `sh`, because the remote login shell is not known in advance.
/// For bash the start-up file is passed through a file descriptor; zsh can
/// only read start-up files from a directory, so a private temporary one is
/// created and removed again as soon as zsh has read it. Any other shell is
/// started normally, without integration.
fn remote_bootstrap() -> String {
    format!(
        r#"# Beerminal: starts the remote shell with the integration loaded.
__beerminal_shell=${{SHELL:-/bin/sh}}
case ${{__beerminal_shell##*/}} in
bash)
    exec "$__beerminal_shell" --rcfile /dev/fd/3 -i 3<<'BEERMINAL_BASH_RC'
exec 3<&-
{BASH_BOOTSTRAP}
{BASH_INTEGRATION}
BEERMINAL_BASH_RC
    ;;
zsh)
    __beerminal_tmp=$(mktemp -d "${{TMPDIR:-/tmp}}/beerminal.XXXXXX") || exec "$__beerminal_shell" -l
    cat > "$__beerminal_tmp/.zshenv" <<'BEERMINAL_ZSH_ENV'
{ZSH_BOOTSTRAP}
if [[ "${{BEERMINAL_REMOTE_TMP:-}}" == */beerminal.* && "$BEERMINAL_REMOTE_TMP" != *..* ]]; then
    command rm -rf -- "$BEERMINAL_REMOTE_TMP"
fi
unset BEERMINAL_REMOTE_TMP
if [[ -o interactive ]]; then
{ZSH_INTEGRATION}
fi
BEERMINAL_ZSH_ENV
    if [ -n "${{ZDOTDIR+set}}" ]; then
        BEERMINAL_USER_ZDOTDIR=$ZDOTDIR
        export BEERMINAL_USER_ZDOTDIR
    fi
    BEERMINAL_REMOTE_TMP=$__beerminal_tmp ZDOTDIR=$__beerminal_tmp exec "$__beerminal_shell" -l
    ;;
*)
    unset BEERMINAL_NONCE
    exec "$__beerminal_shell" -l
    ;;
esac
"#
    )
}

/// Where the integration files were installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationPaths {
    /// Directory holding the files returned by [`integration_files`].
    pub directory: PathBuf,
    /// The user's own `ZDOTDIR`, if they have one, to be restored by the bootstrap.
    pub user_zdotdir: Option<String>,
}

impl IntegrationPaths {
    /// Environment that makes a shell of `kind` load the integration with `nonce`.
    pub(crate) fn environment(
        &self,
        kind: ShellKind,
        nonce: &SessionNonce,
    ) -> Vec<(String, String)> {
        let path = |name: &str| self.directory.join(name).to_string_lossy().into_owned();
        let directory = self.directory.to_string_lossy().into_owned();
        let mut env = vec![
            ("BEERMINAL_NONCE".to_owned(), nonce.as_str().to_owned()),
            ("BEERMINAL_INTEGRATION_DIR".to_owned(), directory),
        ];
        match kind {
            ShellKind::Zsh => {
                env.push(("ZDOTDIR".to_owned(), self.directory.to_string_lossy().into_owned()));
                env.push(("BEERMINAL_ZSH_INTEGRATION".to_owned(), path(ZSH_INTEGRATION_NAME)));
                if let Some(user_dir) = &self.user_zdotdir {
                    env.push(("BEERMINAL_USER_ZDOTDIR".to_owned(), user_dir.clone()));
                }
            }
            ShellKind::Bash => {
                env.push(("BEERMINAL_BASH_INTEGRATION".to_owned(), path(BASH_INTEGRATION_NAME)));
            }
        }
        env
    }

    /// Arguments that make a shell of `kind` load the integration, replacing
    /// the usual ones; `None` if the usual arguments already do.
    pub(crate) fn arguments(&self, kind: ShellKind) -> Option<Vec<String>> {
        match kind {
            // zsh finds the bootstrap through ZDOTDIR.
            ShellKind::Zsh => None,
            // bash has no such variable: the bootstrap is given as its rcfile,
            // and it loads the login files itself.
            ShellKind::Bash => Some(vec![
                "--rcfile".to_owned(),
                self.directory.join(BASH_BOOTSTRAP_NAME).to_string_lossy().into_owned(),
                "-i".to_owned(),
            ]),
        }
    }
}

/// A fresh nonce from the system's random source.
pub(crate) fn random_nonce() -> std::io::Result<SessionNonce> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(SessionNonce::from_random(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zsh_and_bash_are_integrated() {
        assert_eq!(ShellKind::of("/bin/zsh"), Some(ShellKind::Zsh));
        assert_eq!(ShellKind::of("/opt/homebrew/bin/bash"), Some(ShellKind::Bash));
        assert_eq!(ShellKind::of("/usr/bin/fish"), None);
        assert_eq!(ShellKind::of("/usr/local/bin/zsh-wrapper"), None);
    }

    #[test]
    fn bash_gets_the_bootstrap_as_its_rcfile() {
        let paths =
            IntegrationPaths { directory: PathBuf::from("/data/shell"), user_zdotdir: None };
        let arguments = paths.arguments(ShellKind::Bash).unwrap();
        assert_eq!(arguments, ["--rcfile", "/data/shell/bashrc", "-i"]);
        assert_eq!(paths.arguments(ShellKind::Zsh), None);
        let env = paths.environment(ShellKind::Bash, &SessionNonce::from_random([1; 16]));
        assert!(env.iter().any(|(key, value)| key == "BEERMINAL_BASH_INTEGRATION"
            && value == "/data/shell/beerminal.bash"));
        assert!(env.iter().all(|(key, _)| key != "ZDOTDIR"));
    }

    #[test]
    fn the_remote_bootstrap_embeds_the_scripts_between_safe_delimiters() {
        let bootstrap = remote_bootstrap();
        assert!(bootstrap.contains("__beerminal_precmd"));
        for delimiter in ["BEERMINAL_BASH_RC", "BEERMINAL_ZSH_ENV"] {
            assert_eq!(bootstrap.matches(delimiter).count(), 2, "{delimiter} must only delimit");
        }
        // The command that carries it is wrapped in single quotes.
        assert!(!SSH_WRAPPER.contains("b='"));
        let files = integration_files();
        assert!(files.iter().any(|(name, _)| *name == REMOTE_BOOTSTRAP_NAME));
    }

    #[test]
    fn nonces_are_random() {
        assert_ne!(random_nonce().unwrap(), random_nonce().unwrap());
    }

    #[test]
    fn environment_points_zsh_at_the_bootstrap() {
        let paths = IntegrationPaths {
            directory: PathBuf::from("/data/shell"),
            user_zdotdir: Some("/home/me/.zsh".to_owned()),
        };
        let nonce = SessionNonce::from_random([3; 16]);
        let env = paths.environment(ShellKind::Zsh, &nonce);
        let get = |name: &str| env.iter().find(|(key, _)| key == name).map(|(_, v)| v.as_str());
        assert_eq!(get("ZDOTDIR"), Some("/data/shell"));
        assert_eq!(get("BEERMINAL_ZSH_INTEGRATION"), Some("/data/shell/beerminal.zsh"));
        assert_eq!(get("BEERMINAL_USER_ZDOTDIR"), Some("/home/me/.zsh"));
        assert_eq!(get("BEERMINAL_NONCE"), Some(nonce.as_str()));
    }
}
