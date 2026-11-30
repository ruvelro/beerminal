//! The pieces a command line is split into for highlighting.

use std::ops::Range;

/// What a piece of the command line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    /// A command the shell can run.
    Command,
    /// A word in command position that is not a known command.
    UnknownCommand,
    /// An option such as `-l` or `--all`.
    Option,
    String,
    Variable,
    /// `|`, `&&`, `;`, redirections...
    Operator,
    /// A word naming an existing file or directory.
    Path,
    Comment,
    /// Something that cannot be run as written, such as an unclosed quote.
    Error,
    Text,
}

/// A highlighted byte range of the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub range: Range<usize>,
    pub kind: TokenKind,
}
