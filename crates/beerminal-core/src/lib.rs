//! Beerminal domain core.
//!
//! Pure logic and port definitions. This crate performs no I/O: it knows
//! nothing about windows, PTYs, the file system, the network or databases.

#![forbid(unsafe_code)]

pub mod block;
pub mod completion;
pub mod config;
pub mod correction;
pub mod diagnosis;
pub mod followup;
pub mod highlight;
pub mod history;
pub mod input;
pub mod keys;
pub mod links;
pub mod mouse;
pub mod palette;
pub mod paste;
pub mod ports;
pub mod redaction;
pub mod remote;
pub mod screen;
pub mod shell;
pub mod snippet;
pub mod theme;
