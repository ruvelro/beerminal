//! Shell integration protocol: the marks an integrated shell emits.
//!
//! A mark is the escape sequence `ESC ] 7717 ; <nonce> ; <event> [; key=value]... BEL`.
//! Values are percent-encoded. Marks without the session's nonce are ignored,
//! so program output can never forge them.

mod context;
mod event;
mod mark;
mod nonce;
mod scanner;

pub use context::{ShellContext, ShellScope};
pub use event::ShellEvent;
pub use mark::{parse_mark, ShellMark};
pub use nonce::SessionNonce;
pub use scanner::{MarkScanner, Segment};
