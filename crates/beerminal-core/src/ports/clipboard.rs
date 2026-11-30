//! Port for the system clipboard.

#[derive(Debug, thiserror::Error)]
#[error("clipboard unavailable: {0}")]
pub struct ClipboardError(pub String);

/// Access to the system clipboard. Only user actions may reach it;
/// terminal programs never do.
pub trait Clipboard {
    /// The clipboard's text, or `None` if it is empty or holds something else.
    fn read_text(&mut self) -> Option<String>;

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError>;
}
