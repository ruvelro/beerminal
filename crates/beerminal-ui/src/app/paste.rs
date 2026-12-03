//! Pasting, with confirmation for risky text.

use beerminal_core::paste::{encode_paste, paste_risk};

use super::messages::paste_confirmation;
use super::notice::{Notice, Question};
use super::running::Running;
use crate::error::UiError;

impl Running {
    pub(super) fn paste(&mut self) -> Result<(), UiError> {
        let Some(text) = self.clipboard.read_text() else {
            return Ok(());
        };
        if self.settings_text(&text)
            || self.palette_text(&text)
            || self.find_text(&text)
            || self.paste_into_editor(&text)
        {
            return Ok(());
        }
        match paste_risk(&text).filter(|_| self.settings.config.confirm_paste) {
            Some(risk) => {
                self.tab.notice =
                    Some(Notice::ask(paste_confirmation(risk), Question::Paste(text)));
                self.request_redraw();
                Ok(())
            }
            None => self.send_paste(&text),
        }
    }

    pub(super) fn send_paste(&mut self, text: &str) -> Result<(), UiError> {
        let bracketed = self.tab.snapshot.modes.bracketed_paste;
        self.send(encode_paste(text, bracketed))
    }
}
