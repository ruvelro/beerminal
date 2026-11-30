//! A single command run in an integrated shell.

use std::time::Duration;

use super::line::StreamLine;
use crate::shell::ShellContext;

/// How a block ended, if it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockStatus {
    Running,
    Succeeded,
    Failed,
}

/// Where a block is in the output stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockExtent {
    /// First line of the block: its prompt, or its output if the prompt is unknown.
    pub first: StreamLine,
    /// First line of the command's output.
    pub output_start: StreamLine,
    /// The line after the last one; `None` while the command is running.
    pub end: Option<StreamLine>,
}

/// A command, its context and its result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub id: u64,
    pub command: String,
    /// Where the shell was when the command started.
    pub context: ShellContext,
    /// Position in the output; `None` once it can no longer be trusted
    /// (for example after the text was re-wrapped by a resize).
    pub extent: Option<BlockExtent>,
    pub exit_code: Option<i32>,
    /// Time since the session started.
    pub started_at: Duration,
    pub duration: Option<Duration>,
}

impl Block {
    #[must_use]
    pub fn status(&self) -> BlockStatus {
        match self.exit_code {
            None => BlockStatus::Running,
            Some(0) => BlockStatus::Succeeded,
            Some(_) => BlockStatus::Failed,
        }
    }
}
