//! A remembered command and the machine it belongs to.

use crate::shell::{ShellContext, ShellScope};

/// Identifies whose history an entry belongs to: one per user and machine,
/// so commands run on a server never mix with local ones.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HostKey {
    pub user: String,
    /// This machine's name; for a remote shell, the destination the user
    /// typed to reach it.
    pub host: String,
    /// Whether the shell was reached over a connection. Its history is
    /// kept apart from the local one whatever it calls itself.
    pub remote: bool,
}

impl HostKey {
    /// The key for the shell described by `context`, if it is known who and
    /// where it is.
    ///
    /// A remote shell says its own name, and could say another server's to
    /// read or write that one's history. Its machine is therefore the
    /// destination the user typed, which the terminal knows by itself. The
    /// user it reports is kept: within one destination, `root` after a
    /// `sudo -i` is not the same history, and lying about it only mixes up
    /// that server's own.
    #[must_use]
    pub fn from_context(context: &ShellContext) -> Option<Self> {
        let remote = context.scope == ShellScope::Remote;
        let machine = if remote { &context.destination } else { &context.host };
        let user = context.user.clone().filter(|user| !user.is_empty())?;
        let host = machine.clone().filter(|host| !host.is_empty())?;
        Some(Self { user, host, remote })
    }
}

/// One command of the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub command: String,
    pub cwd: Option<String>,
    pub exit_code: Option<i32>,
    /// Seconds since the Unix epoch; `0` when unknown.
    pub started_at: i64,
}

impl HistoryEntry {
    #[must_use]
    pub fn new(command: &str) -> Self {
        Self { command: command.to_owned(), cwd: None, exit_code: None, started_at: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(scope: ShellScope, host: &str, destination: Option<&str>) -> ShellContext {
        ShellContext {
            scope,
            user: Some("ana".to_owned()),
            host: Some(host.to_owned()),
            destination: destination.map(str::to_owned),
            ..ShellContext::default()
        }
    }

    #[test]
    fn a_local_shell_is_known_by_the_name_of_the_machine() {
        let key = HostKey::from_context(&context(ShellScope::Local, "mac", None)).unwrap();
        assert_eq!((key.host.as_str(), key.remote), ("mac", false));
    }

    #[test]
    fn a_remote_shell_is_known_by_what_the_user_typed_not_by_what_it_says() {
        let honest = context(ShellScope::Remote, "web1", Some("ana@web"));
        let impostor = context(ShellScope::Remote, "prod-db", Some("ana@web"));
        let key = HostKey::from_context(&honest).unwrap();
        assert_eq!((key.host.as_str(), key.remote), ("ana@web", true));
        assert_eq!(
            HostKey::from_context(&impostor),
            Some(key),
            "the name it claims changes nothing"
        );
        assert_eq!(HostKey::from_context(&context(ShellScope::Remote, "web1", None)), None);
    }
}
