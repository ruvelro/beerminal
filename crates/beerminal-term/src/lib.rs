//! Terminal adapter: runs a shell on a PTY and emulates its screen.
//!
//! Implements the core's [`beerminal_core::ports::TerminalSession`] port on
//! top of `alacritty_terminal`. No other crate depends on that library.

#![forbid(unsafe_code)]

mod convert;
mod dimensions;
mod emulator;
mod find;
mod integration;
mod io;
mod listener;
mod pieces;
mod scroll;
mod session;
mod shell;

pub use emulator::BlockSpacing;
pub use integration::{integration_files, IntegrationPaths};
pub use session::{PtySession, SessionOptions};
pub use shell::ShellCommand;
