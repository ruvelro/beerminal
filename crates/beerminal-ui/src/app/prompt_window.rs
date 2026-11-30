//! Connects the window to the prompt controller.

use beerminal_core::keys::KeyPress;
use beerminal_core::ports::ScrollRequest;
use beerminal_core::shell::ShellEvent;

use super::messages::history_problem;
use super::paste::Notice;
use super::prompt::KeyResult;
use super::running::Running;
use crate::error::UiError;

impl Running {
    pub(crate) fn shell_event(&mut self, event: ShellEvent) {
        self.prompt.shell_event(event, self.settings.config.editor);
        self.show_prompt_problem();
        self.request_redraw();
    }

    /// Text that did not come from a key press (composed characters).
    pub(crate) fn text_input(&mut self, text: String) -> Result<(), UiError> {
        if self.prompt.insert_text(&text) {
            self.request_redraw();
            return Ok(());
        }
        self.send(text.into_bytes())
    }

    /// Inserts pasted text into the line being edited. Returns `false` when
    /// no line is being edited and the paste must go to the program.
    pub(super) fn paste_into_editor(&mut self, text: &str) -> bool {
        let inserted = self.prompt.insert_text(text);
        if inserted {
            self.request_redraw();
        }
        inserted
    }

    /// Lets the prompt handle a key. Returns `false` when the key must go to the program.
    pub(super) fn editing_key(&mut self, press: &KeyPress) -> Result<bool, UiError> {
        match self
            .prompt
            .key(press, self.session.as_ref(), self.snapshot.modes)?
        {
            KeyResult::NotEditing => return Ok(false),
            KeyResult::Edited => {
                self.session.scroll(ScrollRequest::Bottom);
                self.request_redraw();
            }
            // No redraw: the shell's echo of the line arrives next and
            // replaces the edited text without a flicker.
            KeyResult::SentToShell => {}
        }
        self.show_prompt_problem();
        Ok(true)
    }

    fn show_prompt_problem(&mut self) {
        if let Some(error) = self.prompt.take_problem() {
            self.notice = Some(Notice::info(history_problem(&error)));
            self.request_redraw();
        }
    }
}
