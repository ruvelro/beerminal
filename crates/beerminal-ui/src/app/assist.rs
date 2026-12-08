//! The assistant that explains failed commands, independent of any window.
//!
//! It decides what to offer, what to send, how to show the answer and what
//! accepting it does. Talking to the model happens elsewhere (it blocks);
//! this type only says when to ask and receives the answer.

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use beerminal_core::block::Block;
use beerminal_core::diagnosis::{
    destructive_reason, fails_by_design, git_branch, plan_patch, Diagnosis, ErrorContext,
    PatchPlan, ProposedAction, SYSTEM_PROMPT,
};
use beerminal_core::keys::KeyPress;
use beerminal_core::ports::{AiError, AiProvider, AiRequest, FileSystem, PatchWriter};
use beerminal_core::screen::{wrap_text, PanelLine, PanelTone};
use beerminal_core::shell::ShellScope;

use super::assist_view::{panel_key, shown_lines, window, PanelKey};
use super::messages as text;

const RECENT_COMMANDS: usize = 8;
/// Lines of a preview, a command or a file change shown at a time; the rest
/// is reached by scrolling.
pub(super) const MAX_SHOWN_LINES: usize = 12;

/// What the window must do after the assistant handled something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AssistAction {
    /// Nothing beyond redrawing.
    None,
    /// The event was not for the assistant.
    Ignored,
    /// Ask the model. `consented` says the user has just agreed to sending
    /// this kind of data, which should be remembered.
    Ask { request: AiRequest, generation: u64, consented: bool },
    /// Put this command on the command line, without running it.
    UseCommand(String),
    /// Tell the user something in the notice bar.
    Notify(String),
}

/// A failed command the assistant can be asked about.
struct Failure {
    block: Block,
    output: Option<String>,
}

/// An answer on screen.
pub(super) struct Shown {
    pub(super) diagnosis: Diagnosis,
    /// For a proposed file change: the checked plan, or why it cannot be applied.
    pub(super) plan: Option<Result<PatchPlan, String>>,
    pub(super) warning: Option<&'static str>,
}

impl Shown {
    /// Whether accepting this answer writes to a file.
    fn changes_a_file(&self) -> bool {
        matches!(self.plan, Some(Ok(_)))
    }
}

enum State {
    Idle,
    /// A command failed; help is on offer.
    Offered(Box<Failure>),
    /// Showing what would be sent, waiting for the user's agreement.
    Confirming(AiRequest),
    /// The question is out; the explanation shows as the model writes it.
    Waiting(String),
    Showing(Box<Shown>),
}

pub(crate) struct Assistant {
    provider: Option<Arc<dyn AiProvider>>,
    writer: Arc<dyn PatchWriter>,
    state: State,
    /// Identifies the current question, so late answers to old ones are dropped.
    generation: u64,
    /// Where the failed command ran, for resolving a proposed file change.
    cwd: Option<String>,
    remote: bool,
    recent: VecDeque<String>,
    /// The last change applied, kept to be able to undo it.
    applied: Option<PatchPlan>,
    /// When the question being answered was asked.
    asked_at: Option<Instant>,
    /// How far down the panel's text has been scrolled. Drawing corrects it
    /// to what there is to show.
    scroll: Cell<usize>,
}

/// What the assistant is doing, as the status bar tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssistPhase {
    /// No provider is configured.
    Off,
    Idle,
    /// A command failed and help is on offer.
    Offered,
    Confirming,
    /// Asked at this moment; the answer has not arrived.
    Waiting(Instant),
    Showing,
}

impl Assistant {
    pub(crate) fn new(provider: Option<Arc<dyn AiProvider>>, writer: Arc<dyn PatchWriter>) -> Self {
        Self {
            provider,
            writer,
            state: State::Idle,
            generation: 0,
            cwd: None,
            remote: false,
            recent: VecDeque::new(),
            applied: None,
            asked_at: None,
            scroll: Cell::new(0),
        }
    }

    pub(crate) fn set_provider(&mut self, provider: Option<Arc<dyn AiProvider>>) {
        self.provider = provider;
    }

    /// The provider and model in use, for messages; `None` if the feature is off.
    pub(crate) fn provider_label(&self) -> Option<String> {
        self.provider.as_ref().map(|provider| provider.label())
    }

    /// A command started: whatever was on offer or on screen is stale.
    pub(crate) fn command_started(&mut self) {
        self.dismiss();
    }

    /// Whether help would be offered for `block`: it failed in a way worth
    /// explaining and there is someone to ask. Only then is its output needed.
    pub(crate) fn would_offer(&self, block: &Block) -> bool {
        let failed =
            block.exit_code.is_some_and(|code| code != 0 && !fails_by_design(&block.command, code));
        failed && self.provider.is_some()
    }

    /// A command finished. If it failed in a way worth explaining, help is
    /// offered. `output` is what the command printed, if it is known.
    pub(crate) fn command_finished(&mut self, block: &Block, output: Option<String>) {
        if self.would_offer(block) {
            self.state = State::Offered(Box::new(Failure { block: block.clone(), output }));
        } else {
            self.remember(&block.command);
        }
    }

    /// Starts a diagnosis of the failure on offer. Without the user's
    /// standing consent, what would be sent is shown first.
    pub(crate) fn start(&mut self, files: &dyn FileSystem, consented: bool) -> AssistAction {
        let State::Offered(failure) = std::mem::replace(&mut self.state, State::Idle) else {
            return AssistAction::Notify(text::NOTHING_TO_DIAGNOSE.to_owned());
        };
        let context = &failure.block.context;
        self.remote = context.scope == ShellScope::Remote;
        self.cwd.clone_from(&context.cwd);
        let error = ErrorContext {
            command: failure.block.command.clone(),
            exit_code: failure.block.exit_code.unwrap_or(-1),
            output: failure.output.unwrap_or_default(),
            cwd: context.cwd.clone(),
            shell: context.shell.clone(),
            operating_system: if self.remote { "unknown (remote)" } else { "macOS" }.to_owned(),
            // Only this machine's files can be read here.
            git_branch: context
                .cwd
                .as_deref()
                .filter(|_| !self.remote)
                .and_then(|cwd| git_branch(cwd, files)),
            recent_commands: self.recent.iter().cloned().collect(),
        };
        self.remember(&failure.block.command);
        let request = AiRequest { system: SYSTEM_PROMPT.to_owned(), message: error.to_message() };
        if consented {
            self.ask(request, false)
        } else {
            self.scroll.set(0);
            self.state = State::Confirming(request);
            AssistAction::None
        }
    }

    /// Lets the assistant handle a key while it has something on screen.
    ///
    /// The panel takes the plain keys, so that typing does not reach the
    /// shell behind it, but leaves the window's shortcuts alone. Enter never
    /// writes to a file: a typed-ahead Enter that lands on an answer must
    /// not apply a change nobody read. That takes ⌘Enter.
    pub(crate) fn key(&mut self, press: &KeyPress) -> AssistAction {
        if matches!(self.state, State::Idle | State::Offered(_)) {
            // An offer does not capture the keyboard: typing goes on as usual.
            return AssistAction::Ignored;
        }
        let Some(key) = panel_key(press) else {
            return AssistAction::Ignored;
        };
        if let PanelKey::Scroll(lines) = key {
            self.scroll.set(self.scroll.get().saturating_add_signed(lines));
            return AssistAction::None;
        }
        match (std::mem::replace(&mut self.state, State::Idle), key) {
            (State::Confirming(request), PanelKey::Accept | PanelKey::Apply) => {
                self.ask(request, true)
            }
            (State::Showing(shown), PanelKey::Apply) => self.accept(*shown),
            (State::Showing(shown), PanelKey::Accept) if !shown.changes_a_file() => {
                self.accept(*shown)
            }
            (State::Waiting(_), PanelKey::Dismiss) => {
                // Cancelled: the answer, if it comes, belongs to nobody.
                self.generation += 1;
                AssistAction::None
            }
            (_, PanelKey::Dismiss) => AssistAction::None,
            (state, _) => {
                self.state = state;
                AssistAction::None
            }
        }
    }

    /// The model answered question `generation`.
    pub(crate) fn answered(
        &mut self,
        generation: u64,
        result: Result<Diagnosis, AiError>,
        files: &dyn FileSystem,
    ) -> AssistAction {
        if generation != self.generation || !matches!(self.state, State::Waiting(_)) {
            return AssistAction::Ignored;
        }
        self.state = State::Idle;
        let diagnosis = match result {
            Ok(diagnosis) => diagnosis,
            Err(error) => return AssistAction::Notify(text::diagnosis_failed(&error)),
        };
        let (plan, warning) = match &diagnosis.action {
            Some(ProposedAction::Command(command)) => (None, destructive_reason(command)),
            Some(ProposedAction::Patch(_)) if self.remote => {
                (Some(Err(text::NO_REMOTE_PATCHES.to_owned())), None)
            }
            Some(ProposedAction::Patch(patch)) => {
                let plan = plan_patch(patch, self.cwd.as_deref(), files);
                (Some(plan.map_err(|error| text::patch_refused(&error))), None)
            }
            None => (None, None),
        };
        self.scroll.set(0);
        self.state = State::Showing(Box::new(Shown { diagnosis, plan, warning }));
        AssistAction::None
    }

    /// Part of the explanation of question `generation` has arrived.
    /// Returns whether there is something new to draw.
    pub(crate) fn progressed(&mut self, generation: u64, preview: String) -> bool {
        match &mut self.state {
            State::Waiting(shown) if generation == self.generation && *shown != preview => {
                *shown = preview;
                true
            }
            _ => false,
        }
    }

    /// What the assistant is doing, for the status bar.
    pub(crate) fn phase(&self) -> AssistPhase {
        match (&self.provider, &self.state) {
            (None, _) => AssistPhase::Off,
            (Some(_), State::Idle) => AssistPhase::Idle,
            (Some(_), State::Offered(_)) => AssistPhase::Offered,
            (Some(_), State::Confirming(_)) => AssistPhase::Confirming,
            (Some(_), State::Waiting(_)) => {
                AssistPhase::Waiting(self.asked_at.unwrap_or_else(Instant::now))
            }
            (Some(_), State::Showing(_)) => AssistPhase::Showing,
        }
    }

    /// Reverts the last applied file change.
    pub(crate) fn undo(&mut self) -> AssistAction {
        let Some(plan) = self.applied.take() else {
            return AssistAction::Notify(text::NOTHING_TO_UNDO.to_owned());
        };
        match self.writer.replace(&plan.path, &plan.updated, &plan.original) {
            Ok(()) => AssistAction::Notify(text::patch_undone(&plan.path)),
            Err(reason) => AssistAction::Notify(text::patch_failed(&reason)),
        }
    }

    /// What to draw over the bottom of the screen, `width` columns wide.
    pub(crate) fn lines(&self, width: usize) -> Option<Vec<PanelLine>> {
        let label = self.provider_label().unwrap_or_default();
        let width = width.saturating_sub(2).max(10);
        let muted = |line: String| PanelLine::new(line, PanelTone::Muted);
        let normal = |lines: Vec<String>| -> Vec<PanelLine> {
            lines.into_iter().map(|line| PanelLine::new(line, PanelTone::Normal)).collect()
        };
        match &self.state {
            State::Idle => None,
            State::Offered(failure) => {
                Some(vec![muted(text::diagnosis_offer(failure.block.exit_code.unwrap_or(-1)))])
            }
            State::Waiting(preview) => {
                let mut lines = vec![muted(text::waiting_for(&label))];
                lines.extend(window(normal(wrap_text(preview, width)), &self.scroll));
                Some(lines)
            }
            State::Confirming(request) => {
                let mut lines = vec![muted(text::will_send_to(&label))];
                lines.extend(window(normal(wrap_text(&request.message, width)), &self.scroll));
                lines.push(muted(text::CONFIRM_SEND.to_owned()));
                Some(lines)
            }
            State::Showing(shown) => Some(shown_lines(shown, &label, width, &self.scroll)),
        }
    }

    fn ask(&mut self, request: AiRequest, consented: bool) -> AssistAction {
        self.generation += 1;
        self.asked_at = Some(Instant::now());
        self.scroll.set(0);
        self.state = State::Waiting(String::new());
        AssistAction::Ask { request, generation: self.generation, consented }
    }

    fn accept(&mut self, shown: Shown) -> AssistAction {
        match (shown.diagnosis.action, shown.plan) {
            (Some(ProposedAction::Command(command)), _) => AssistAction::UseCommand(command),
            (Some(ProposedAction::Patch(_)), Some(Ok(plan))) => {
                match self.writer.replace(&plan.path, &plan.original, &plan.updated) {
                    Ok(()) => {
                        let notice = text::patch_applied(&plan.path);
                        self.applied = Some(plan);
                        AssistAction::Notify(notice)
                    }
                    Err(reason) => AssistAction::Notify(text::patch_failed(&reason)),
                }
            }
            _ => AssistAction::None,
        }
    }

    fn dismiss(&mut self) {
        if matches!(self.state, State::Waiting(_)) {
            self.generation += 1;
        }
        self.state = State::Idle;
    }

    fn remember(&mut self, command: &str) {
        self.recent.push_back(command.to_owned());
        if self.recent.len() > RECENT_COMMANDS {
            self.recent.pop_front();
        }
    }
}
