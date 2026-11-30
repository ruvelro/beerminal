//! What the shell reports about where it is running.

/// Identity and location of the shell at a prompt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShellContext {
    pub cwd: Option<String>,
    pub user: Option<String>,
    pub host: Option<String>,
    pub shell: Option<String>,
    /// The shell's own history file, if it has one.
    pub history_file: Option<String>,
}
