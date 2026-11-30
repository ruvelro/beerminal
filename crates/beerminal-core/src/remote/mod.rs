//! Access to the files of a remote shell's machine.
//!
//! The terminal cannot read a server's files itself. Instead it asks the
//! integrated remote shell, over the connection that is already open: a
//! request is typed to the shell as a special key sequence, and the shell
//! answers with an authenticated mark. Answers are cached so that the rest
//! of the program can keep using the ordinary [`FileSystem`] interface.
//!
//! [`FileSystem`]: crate::ports::FileSystem

mod cache;
mod query;

pub use cache::RemoteFiles;
pub use query::{encode_request, Query};
