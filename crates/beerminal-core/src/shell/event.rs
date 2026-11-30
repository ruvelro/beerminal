//! What the interface needs to know about the shell's activity.

use super::context::ShellContext;
use crate::block::Block;

/// A change in the shell's state, derived from its marks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellEvent {
    /// The shell is waiting for a command line.
    PromptReady(ShellContext),
    CommandStarted(Block),
    CommandFinished(Block),
    /// The local shell is connecting to `destination` and waits to be told
    /// whether to integrate the remote shell.
    RemoteRequested {
        destination: String,
    },
    /// The shell answered the file query `id`.
    QueryAnswered {
        id: u64,
        data: Option<String>,
    },
    /// The names the shell knows (commands and variables) changed.
    NamesChanged {
        commands: Vec<String>,
        variables: Vec<String>,
    },
}
