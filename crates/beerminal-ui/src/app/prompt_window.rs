//! Connects the window to the prompt controller.

use std::time::Instant;

use beerminal_core::config::RemotePolicy;
use beerminal_core::keys::KeyPress;
use beerminal_core::ports::ScrollRequest;
use beerminal_core::shell::ShellEvent;

use super::messages::{history_problem, integrate_remote_question};
use super::notice::{Notice, Question};
use super::prompt::KeyResult;
use super::running::Running;
use crate::error::UiError;

impl Running {
    pub(crate) fn shell_event(&mut self, event: ShellEvent) -> Result<(), UiError> {
        match &event {
            ShellEvent::RemoteRequested { destination } => {
                return self.remote_requested(destination)
            }
            ShellEvent::PromptReady(context) => {
                self.tab.note_context(context);
                let files = self.tab.prompt.local_files();
                self.tab.status.prompt_ready(context, files);
            }
            ShellEvent::CommandStarted(_) => {
                self.tab.assistant.command_started();
                self.tab.status.command_started(Instant::now());
            }
            ShellEvent::CommandFinished(block) => {
                self.tab.status.command_finished(block);
                self.command_finished(block)?;
            }
            _ => {}
        }
        self.tab.prompt.shell_event(event, self.settings.config.editor);
        self.show_prompt_problem();
        self.request_redraw();
        Ok(())
    }

    /// The local shell is connecting to a server: decide, or ask, whether to
    /// integrate the shell at the other end.
    fn remote_requested(&mut self, destination: &str) -> Result<(), UiError> {
        let decided = match self.settings.config.ssh_integration {
            RemotePolicy::Always => Some(true),
            RemotePolicy::Never => Some(false),
            RemotePolicy::Ask => self.remote_hosts.decision(destination),
        };
        match decided {
            Some(integrate) => self.tab.session.answer_remote(integrate)?,
            None => {
                let question = Question::IntegrateRemote(destination.to_owned());
                self.tab.notice =
                    Some(Notice::ask(integrate_remote_question(destination), question));
                self.request_redraw();
            }
        }
        Ok(())
    }

    /// Text that did not come from a key press (composed characters).
    pub(crate) fn text_input(&mut self, text: String) -> Result<(), UiError> {
        if self.settings_text(&text)
            || self.palette_text(&text)
            || self.find_text(&text)
            || self.paste_into_editor(&text)
        {
            return Ok(());
        }
        self.send(text.into_bytes())
    }

    /// Inserts pasted text into the line being edited. Returns `false` when
    /// no line is being edited and the paste must go to the program.
    pub(super) fn paste_into_editor(&mut self, text: &str) -> bool {
        let inserted = self.tab.prompt.insert_text(text);
        if inserted {
            self.request_redraw();
        }
        inserted
    }

    /// Lets the prompt handle a key. Returns `false` when the key must go to the program.
    pub(super) fn editing_key(&mut self, press: &KeyPress) -> Result<bool, UiError> {
        match self.tab.prompt.key(press, self.tab.session.as_ref(), self.tab.snapshot.modes)? {
            KeyResult::NotEditing => return Ok(false),
            KeyResult::Edited => {
                self.tab.session.scroll(ScrollRequest::Bottom);
                self.request_redraw();
            }
            // No redraw: the shell's echo of the line arrives next and
            // replaces the edited text without a flicker.
            KeyResult::SentToShell => {}
        }
        self.tab.prompt.send_queries(self.tab.session.as_ref())?;
        self.show_prompt_problem();
        Ok(true)
    }

    fn show_prompt_problem(&mut self) {
        if let Some(error) = self.tab.prompt.take_problem() {
            self.tab.notice = Some(Notice::info(history_problem(&error)));
            self.request_redraw();
        }
    }
}
