//! The notice bar: a message over the last row, sometimes a question.

use beerminal_core::keys::KeyPress;
use beerminal_core::ports::SessionError;

use super::keyboard::answer_key;
use super::messages::session_failed;
use super::running::Running;
use crate::error::UiError;

/// What a notice is waiting to be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Question {
    /// Whether to paste this text.
    Paste(String),
    /// Whether to integrate the shell of this server.
    IntegrateRemote(String),
}

/// A message shown over the last row, optionally waiting for an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    text: String,
    question: Option<Question>,
}

impl Notice {
    pub(crate) fn info(text: String) -> Self {
        Self { text, question: None }
    }

    pub(crate) fn ask(text: String, question: Question) -> Self {
        Self { text, question: Some(question) }
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }
}

impl Running {
    /// Tells the user that the session of this tab failed, instead of
    /// closing the window. The same failure repeated (every frame, if it
    /// comes from drawing) is shown once and asks for no further redraw.
    pub(super) fn report_session_error(&mut self, error: &SessionError) {
        let notice = Notice::info(session_failed(error));
        if self.tab.notice.as_ref() != Some(&notice) {
            // A pending question is not thrown away for an error message.
            if self.tab.notice.as_ref().is_none_or(|current| current.question.is_none()) {
                self.tab.notice = Some(notice);
            }
            self.request_redraw();
        }
    }

    /// Lets the visible notice react to a key. Returns `true` if the key was
    /// consumed and must not reach the program.
    pub(super) fn answer_notice(&mut self, press: &KeyPress) -> Result<bool, UiError> {
        let Some(notice) = self.tab.notice.take() else {
            return Ok(false);
        };
        self.request_redraw();
        let Some(question) = notice.question.clone() else {
            // Informational notices disappear with any key, which is then handled normally.
            return Ok(false);
        };
        match (answer_key(press), question) {
            // Any key other than Enter or Escape keeps the question on screen.
            (None, _) => self.tab.notice = Some(notice),
            (Some(true), Question::Paste(text)) => self.send_paste(&text)?,
            (Some(false), Question::Paste(_)) => {}
            (Some(accepted), Question::IntegrateRemote(destination)) => {
                self.remote_hosts.remember(&destination, accepted);
                self.tab.session.answer_remote(accepted)?;
            }
        }
        Ok(true)
    }
}
