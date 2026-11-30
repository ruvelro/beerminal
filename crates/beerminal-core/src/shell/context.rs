//! What the shell reports about where it is running.

/// Whether a shell runs on this machine or was reached over a connection.
///
/// The terminal decides this from which secret the shell's marks carry; a
/// shell cannot choose its own scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ShellScope {
    #[default]
    Local,
    Remote,
}

/// Identity and location of the shell at a prompt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShellContext {
    pub scope: ShellScope,
    pub cwd: Option<String>,
    pub user: Option<String>,
    pub host: Option<String>,
    pub shell: Option<String>,
    /// The user's home directory on the shell's machine.
    pub home: Option<String>,
    /// The shell's own history file, if it has one.
    pub history_file: Option<String>,
    /// For a remote shell, what the user typed to reach it (`ssh` destination).
    pub destination: Option<String>,
}
