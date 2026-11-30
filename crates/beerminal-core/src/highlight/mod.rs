//! Syntax highlighting of a shell command line.

mod classify;
mod lexer;
mod paths;
mod token;

pub use classify::{highlight, Lookup};
pub use lexer::is_incomplete;
pub(crate) use lexer::{lex, shell_words, Lexeme};
pub use paths::resolve_shell_path;
pub use token::{Token, TokenKind};
