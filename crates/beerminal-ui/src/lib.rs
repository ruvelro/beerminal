//! Window, rendering and input for Beerminal.
//!
//! Depends only on the core: everything outside the window (sessions,
//! settings, clipboard, link opening) is reached through core ports.

#![forbid(unsafe_code)]

mod app;
mod error;
mod gpu;
mod input;
mod layout;
mod render;
mod services;

pub use app::run;
pub use error::UiError;
pub use services::{AiFactory, HistoryFactory, Services, SessionFactory, SessionRequest};
