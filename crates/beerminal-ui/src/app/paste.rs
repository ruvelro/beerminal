//! Pasting, with confirmation for risky text, and the notice bar.

use beerminal_core::keys::KeyPress;
use beerminal_core::paste::{encode_paste, paste_risk};

use super::keyboard::answer_key;
use super::messages::paste_confirmation;
use super::running::Running;
use crate::error::UiError;

/// A message shown over the last row, optionally waiting for an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    text: String,
    /// Text that will be pasted if the user accepts.
    pending_paste: Option<String>,
}

impl Notice {
    pub(crate) fn info(text: String) -> Self {
        Self {
            text,
            pending_paste: None,
        }
    }

    fn confirm_paste(text: String, paste: String) -> Self {
        Self {
            text,
            pending_paste: Some(paste),
        }
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }
}

impl Running {
    pub(super) fn paste(&mut self) -> Result<(), UiError> {
        let Some(text) = self.clipboard.read_text() else {
            return Ok(());
        };
        if self.paste_into_editor(&text) {
            return Ok(());
        }
        match paste_risk(&text).filter(|_| self.settings.config.confirm_paste) {
            Some(risk) => {
                self.notice = Some(Notice::confirm_paste(paste_confirmation(risk), text));
                self.request_redraw();
                Ok(())
            }
            None => self.send_paste(&text),
        }
    }

    /// Lets the visible notice react to a key. Returns `true` if the key was
    /// consumed and must not reach the program.
    pub(super) fn answer_notice(&mut self, press: &KeyPress) -> Result<bool, UiError> {
        let Some(notice) = self.notice.take() else {
            return Ok(false);
        };
        self.request_redraw();
        let Some(paste) = notice.pending_paste.clone() else {
            // Informational notices disappear with any key, which is then handled normally.
            return Ok(false);
        };
        match answer_key(press) {
            Some(true) => self.send_paste(&paste)?,
            Some(false) => {}
            // Any other key keeps the question on screen.
            None => self.notice = Some(notice),
        }
        Ok(true)
    }

    fn send_paste(&mut self, text: &str) -> Result<(), UiError> {
        let bracketed = self.snapshot.modes.bracketed_paste;
        self.send(encode_paste(text, bracketed))
    }
}
