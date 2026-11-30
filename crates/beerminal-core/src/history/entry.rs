//! A remembered command and the machine it belongs to.

use crate::shell::ShellContext;

/// Identifies whose history an entry belongs to: one per user and machine,
/// so commands run on a server never mix with local ones.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HostKey {
    pub user: String,
    pub host: String,
}

impl HostKey {
    /// The key for the shell described by `context`, if it said who and where it is.
    #[must_use]
    pub fn from_context(context: &ShellContext) -> Option<Self> {
        let user = context.user.clone().filter(|user| !user.is_empty())?;
        let host = context.host.clone().filter(|host| !host.is_empty())?;
        Some(Self { user, host })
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
        Self {
            command: command.to_owned(),
            cwd: None,
            exit_code: None,
            started_at: 0,
        }
    }
}
