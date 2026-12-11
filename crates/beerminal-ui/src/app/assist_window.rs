//! Connects the window to the diagnosis assistant.

use std::sync::Arc;

use beerminal_core::block::Block;
use beerminal_core::diagnosis::{explanation_so_far, Diagnosis};
use beerminal_core::keys::KeyPress;
use beerminal_core::ports::{AiError, AiProvider, AiRequest};

use super::assist::AssistAction;
use super::messages::{AI_NOT_CONFIGURED, COMMAND_COPIED, COMMAND_NOT_PLACED};
use super::notice::Notice;
use super::running::Running;
use super::AppEvent;
use crate::error::UiError;

impl Running {
    /// A command finished: let the assistant decide whether to offer help.
    pub(super) fn command_finished(&mut self, block: &Block) -> Result<(), UiError> {
        // Collecting the output walks the scrollback: only for a failure
        // that will be offered, not for every command of every tab.
        let offered = self.tab.assistant.would_offer(block);
        let output = offered.then(|| self.tab.session.block_output(block.id)).flatten();
        self.tab.assistant.command_finished(block, output);
        if offered && self.settings.config.ai_automatic {
            return self.diagnose_if_offered();
        }
        Ok(())
    }

    /// The user asked for the last failure to be explained.
    pub(super) fn diagnose(&mut self) -> Result<(), UiError> {
        if self.tab.assistant.provider_label().is_none() {
            self.tab.notice = Some(Notice::info(AI_NOT_CONFIGURED.to_owned()));
            self.request_redraw();
            return Ok(());
        }
        self.diagnose_if_offered()
    }

    /// Lets the assistant handle a key. Returns whether it consumed it.
    pub(super) fn assistant_key(&mut self, press: &KeyPress) -> Result<bool, UiError> {
        let action = self.tab.assistant.key(press);
        self.perform(action)
    }

    /// Part of the model's explanation arrived from the background thread.
    pub(crate) fn diagnosis_progressed(&mut self, generation: u64, preview: String) {
        if self.tab.assistant.progressed(generation, preview) {
            self.request_redraw();
        }
    }

    /// The model's answer arrived from the background thread.
    pub(crate) fn diagnosis_arrived(
        &mut self,
        generation: u64,
        result: Result<Diagnosis, AiError>,
    ) -> Result<(), UiError> {
        let action = self.tab.assistant.answered(generation, result, self.tab.prompt.local_files());
        self.perform(action).map(drop)
    }

    pub(super) fn undo_patch(&mut self) -> Result<(), UiError> {
        let action = self.tab.assistant.undo();
        self.perform(action).map(drop)
    }

    fn diagnose_if_offered(&mut self) -> Result<(), UiError> {
        let consented =
            self.consent_key().is_some_and(|key| self.remote_hosts.decision(&key) == Some(true));
        let action = self.tab.assistant.start(self.tab.prompt.local_files(), consented);
        self.perform(action).map(drop)
    }

    /// Carries out what the assistant decided. Returns `false` if the
    /// assistant had nothing to do with the event.
    fn perform(&mut self, action: AssistAction) -> Result<bool, UiError> {
        match action {
            AssistAction::Ignored => return Ok(false),
            AssistAction::None => {}
            AssistAction::Notify(text) => self.tab.notice = Some(Notice::info(text)),
            AssistAction::UseCommand(command) => {
                // Never run it: it goes on the line for the user to review.
                if !self.paste_into_editor(&command) {
                    self.hand_over_command(&command)?;
                }
            }
            AssistAction::Ask { request, generation, consented } => {
                if let (true, Some(key)) = (consented, self.consent_key()) {
                    self.remote_hosts.remember(&key, true);
                }
                if let Some(provider) = self.ai_provider.clone() {
                    self.ask_in_background(provider, request, generation);
                }
            }
        }
        self.request_redraw();
        Ok(true)
    }

    /// Gives a proposed command to the program at the prompt when the
    /// editor is not in charge. Without bracketed paste a line break would
    /// be read as Enter and run the lines before it, so a command of several
    /// lines goes to the clipboard instead, for the user to paste.
    fn hand_over_command(&mut self, command: &str) -> Result<(), UiError> {
        if self.tab.snapshot.modes.bracketed_paste || !command.contains('\n') {
            return self.send_paste(command);
        }
        let notice = match self.clipboard.write_text(command) {
            Ok(()) => COMMAND_COPIED,
            Err(_) => COMMAND_NOT_PLACED,
        };
        self.tab.notice = Some(Notice::info(notice.to_owned()));
        Ok(())
    }

    /// Asks the model on another thread, so the window stays responsive.
    fn ask_in_background(
        &self,
        provider: Arc<dyn AiProvider>,
        request: AiRequest,
        generation: u64,
    ) {
        let proxy = self.proxy.clone();
        let tab = self.tab.id;
        let spawned = std::thread::Builder::new().name("ai-request".to_owned()).spawn(move || {
            let mut shown = String::new();
            let result = provider.diagnose_streaming(&request, &mut |written| {
                let Some(preview) = explanation_so_far(written) else { return };
                if preview != shown {
                    shown.clone_from(&preview);
                    let _ =
                        proxy.send_event(AppEvent::DiagnosisProgress { tab, generation, preview });
                }
            });
            // Fails only when the window is already closing.
            let _ = proxy.send_event(AppEvent::Diagnosis { tab, generation, result });
        });
        if let Err(error) = spawned {
            let failure = Err(AiError::Network(error.to_string()));
            let _ = self.proxy.send_event(AppEvent::Diagnosis { tab, generation, result: failure });
        }
    }

    /// Under which name the user's agreement to send data to the current
    /// provider is remembered.
    fn consent_key(&self) -> Option<String> {
        self.tab.assistant.provider_label().map(|label| format!("ai-consent:{label}"))
    }
}
