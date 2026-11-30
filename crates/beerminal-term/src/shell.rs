//! Which program a session runs and with what environment.

use std::collections::HashMap;
use std::path::PathBuf;

use alacritty_terminal::tty::{Options, Shell};

const FALLBACK_SHELL: &str = "/bin/zsh";

/// The shell to launch for a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellCommand {
    pub program: String,
    pub args: Vec<String>,
    pub working_directory: Option<PathBuf>,
    /// Extra environment variables for the shell.
    pub env: Vec<(String, String)>,
}

impl ShellCommand {
    /// The user's login shell, started in their home directory.
    ///
    /// `shell` and `home` are the values of `$SHELL` and `$HOME`; they are
    /// parameters so that this module does not read the process environment.
    #[must_use]
    pub fn login(shell: Option<String>, home: Option<PathBuf>) -> Self {
        let program = shell
            .filter(|path| path.starts_with('/'))
            .unwrap_or_else(|| FALLBACK_SHELL.to_owned());
        Self {
            program,
            args: vec!["-l".to_owned()],
            working_directory: home,
            env: Vec::new(),
        }
    }

    pub(crate) fn into_pty_options(self) -> Options {
        Options {
            shell: Some(Shell::new(self.program, self.args)),
            working_directory: self.working_directory,
            drain_on_exit: false,
            env: session_environment().into_iter().chain(self.env).collect(),
        }
    }
}

/// Variables that describe this terminal to the programs running in it.
fn session_environment() -> HashMap<String, String> {
    [
        ("TERM", "xterm-256color"),
        ("COLORTERM", "truecolor"),
        ("TERM_PROGRAM", "beerminal"),
        ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_given_absolute_shell() {
        let command = ShellCommand::login(Some("/opt/homebrew/bin/fish".to_owned()), None);
        assert_eq!(command.program, "/opt/homebrew/bin/fish");
        assert_eq!(command.args, ["-l"]);
    }

    #[test]
    fn falls_back_when_shell_is_missing_or_relative() {
        assert_eq!(ShellCommand::login(None, None).program, FALLBACK_SHELL);
        assert_eq!(
            ShellCommand::login(Some("zsh".to_owned()), None).program,
            FALLBACK_SHELL
        );
        assert_eq!(
            ShellCommand::login(Some(String::new()), None).program,
            FALLBACK_SHELL
        );
    }

    #[test]
    fn environment_advertises_terminal_capabilities() {
        let env = session_environment();
        assert_eq!(env.get("TERM").map(String::as_str), Some("xterm-256color"));
        assert_eq!(env.get("COLORTERM").map(String::as_str), Some("truecolor"));
    }
}
