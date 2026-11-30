//! System clipboard adapter.

use arboard::Clipboard as SystemBoard;
use beerminal_core::ports::{Clipboard, ClipboardError};

/// The macOS pasteboard. The connection is opened on first use.
#[derive(Default)]
pub struct SystemClipboard {
    board: Option<SystemBoard>,
}

impl std::fmt::Debug for SystemClipboard {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SystemClipboard")
            .finish_non_exhaustive()
    }
}

impl SystemClipboard {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn board(&mut self) -> Result<&mut SystemBoard, ClipboardError> {
        if self.board.is_none() {
            self.board = Some(SystemBoard::new().map_err(clipboard_error)?);
        }
        self.board
            .as_mut()
            .ok_or_else(|| ClipboardError("not initialised".to_owned()))
    }
}

impl Clipboard for SystemClipboard {
    fn read_text(&mut self) -> Option<String> {
        self.board()
            .ok()?
            .get_text()
            .ok()
            .filter(|text| !text.is_empty())
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.board()?.set_text(text).map_err(clipboard_error)
    }
}

fn clipboard_error(error: arboard::Error) -> ClipboardError {
    ClipboardError(error.to_string())
}
