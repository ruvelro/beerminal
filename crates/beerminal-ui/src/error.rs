//! Errors of the interface layer.

use beerminal_core::ports::SessionError;

#[derive(Debug, thiserror::Error)]
pub enum UiError {
    #[error("event loop failure: {0}")]
    EventLoop(String),
    #[error("could not create the window: {0}")]
    Window(String),
    #[error("graphics failure: {0}")]
    Gpu(String),
    #[error("font failure: {0}")]
    Font(String),
    #[error(transparent)]
    Session(#[from] SessionError),
}
