//! The assistant that explains failed commands, independent of any window.
//!
//! It decides what to offer, what to send, how to show the answer and what
//! accepting it does. Talking to the model happens elsewhere (it blocks);
//! this type only says when to ask and receives the answer.

use std::collections::VecDeque;
use std::sync::Arc;

use beerminal_core::block::Block;
use beerminal_core::diagnosis::{
    destructive_reason, fails_by_design, git_branch, plan_patch, Diagnosis, ErrorContext,
    PatchPlan, ProposedAction, SYSTEM_PROMPT,
};
use beerminal_core::keys::KeyPress;
use beerminal_core::ports::{AiError, AiProvider, AiRequest, FileSystem, PatchWriter};
use beerminal_core::screen::{wrap_text, PanelLine, PanelTone};
use beerminal_core::shell::ShellScope;

use super::keyboard::answer_key;
use super::messages as text;

const RECENT_COMMANDS: usize = 8;
/// Lines of a preview or of each side of a file change shown at most.
const MAX_SHOWN_LINES: usize = 10;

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
struct Shown {
    diagnosis: Diagnosis,
    /// For a proposed file change: the checked plan, or why it cannot be applied.
    plan: Option<Result<PatchPlan, String>>,
    warning: Option<&'static str>,
}

enum State {
    Idle,
    /// A command failed; help is on offer.
    Offered(Box<Failure>),
    /// Showing what would be sent, waiting for the user's agreement.
    Confirming(AiRequest),
    Waiting,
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

    /// A command finished. If it failed in a way worth explaining, help is
    /// offered. `output` is what the command printed, if it is known.
    pub(crate) fn command_finished(&mut self, block: &Block, output: Option<String>) {
        let failed =
            block.exit_code.is_some_and(|code| code != 0 && !fails_by_design(&block.command, code));
        if failed && self.provider.is_some() {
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
            self.state = State::Confirming(request);
            AssistAction::None
        }
    }

    /// Lets the assistant handle a key while it has something on screen.
    pub(crate) fn key(&mut self, press: &KeyPress, files: &dyn FileSystem) -> AssistAction {
        let answer = answer_key(press);
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => AssistAction::Ignored,
            // An offer does not capture the keyboard: typing goes on as usual.
            offered @ State::Offered(_) => {
                self.state = offered;
                AssistAction::Ignored
            }
            State::Confirming(request) => match answer {
                Some(true) => self.ask(request, true),
                Some(false) => AssistAction::None,
                None => {
                    self.state = State::Confirming(request);
                    AssistAction::None
                }
            },
            State::Waiting => {
                if answer == Some(false) {
                    // Cancelled: the answer, if it comes, belongs to nobody.
                    self.generation += 1;
                } else {
                    self.state = State::Waiting;
                }
                AssistAction::None
            }
            State::Showing(shown) => match answer {
                Some(true) => self.accept(*shown, files),
                Some(false) => AssistAction::None,
                None => {
                    self.state = State::Showing(shown);
                    AssistAction::None
                }
            },
        }
    }

    /// The model answered question `generation`.
    pub(crate) fn answered(
        &mut self,
        generation: u64,
        result: Result<Diagnosis, AiError>,
        files: &dyn FileSystem,
    ) -> AssistAction {
        if generation != self.generation || !matches!(self.state, State::Waiting) {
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
        self.state = State::Showing(Box::new(Shown { diagnosis, plan, warning }));
        AssistAction::None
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
        match &self.state {
            State::Idle => None,
            State::Offered(failure) => {
                Some(vec![muted(text::diagnosis_offer(failure.block.exit_code.unwrap_or(-1)))])
            }
            State::Waiting => Some(vec![muted(text::waiting_for(&label))]),
            State::Confirming(request) => {
                let mut lines = vec![muted(text::will_send_to(&label))];
                lines.extend(clipped(wrap_text(&request.message, width), PanelTone::Normal, ""));
                lines.push(muted(text::CONFIRM_SEND.to_owned()));
                Some(lines)
            }
            State::Showing(shown) => Some(shown_lines(shown, &label, width)),
        }
    }

    fn ask(&mut self, request: AiRequest, consented: bool) -> AssistAction {
        self.generation += 1;
        self.state = State::Waiting;
        AssistAction::Ask { request, generation: self.generation, consented }
    }

    fn accept(&mut self, shown: Shown, _files: &dyn FileSystem) -> AssistAction {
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
        if matches!(self.state, State::Waiting) {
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

fn shown_lines(shown: &Shown, label: &str, width: usize) -> Vec<PanelLine> {
    let muted = |line: String| PanelLine::new(line, PanelTone::Muted);
    let mut lines = vec![muted(text::answer_from(label))];
    lines.extend(
        wrap_text(&shown.diagnosis.explanation, width)
            .into_iter()
            .map(|line| PanelLine::new(line, PanelTone::Normal)),
    );
    match (&shown.diagnosis.action, &shown.plan) {
        (Some(ProposedAction::Command(command)), _) => {
            lines.extend(clipped(
                wrap_text(command, width.saturating_sub(2)),
                PanelTone::Added,
                "$ ",
            ));
            if let Some(reason) = shown.warning {
                lines.push(PanelLine::new(text::dangerous_command(reason), PanelTone::Warning));
            }
            lines.push(muted(text::ACCEPT_COMMAND.to_owned()));
        }
        (Some(ProposedAction::Patch(patch)), Some(Ok(plan))) => {
            lines.push(muted(patch.path.clone()));
            lines.extend(clipped(
                wrap_text(&plan.removed, width.saturating_sub(2)),
                PanelTone::Removed,
                "- ",
            ));
            lines.extend(clipped(
                wrap_text(&plan.added, width.saturating_sub(2)),
                PanelTone::Added,
                "+ ",
            ));
            lines.push(muted(text::ACCEPT_PATCH.to_owned()));
        }
        (Some(ProposedAction::Patch(patch)), Some(Err(reason))) => {
            lines.push(muted(patch.path.clone()));
            lines.push(PanelLine::new(reason.clone(), PanelTone::Warning));
            lines.push(muted(text::CLOSE_ANSWER.to_owned()));
        }
        _ => lines.push(muted(text::CLOSE_ANSWER.to_owned())),
    }
    lines
}

/// At most [`MAX_SHOWN_LINES`] of `lines`, each with `prefix`, noting any omission.
fn clipped(lines: Vec<String>, tone: PanelTone, prefix: &str) -> Vec<PanelLine> {
    let omitted = lines.len().saturating_sub(MAX_SHOWN_LINES);
    let mut shown: Vec<PanelLine> = lines
        .into_iter()
        .take(MAX_SHOWN_LINES)
        .map(|line| PanelLine::new(format!("{prefix}{line}"), tone))
        .collect();
    if omitted > 0 {
        shown.push(PanelLine::new(text::lines_omitted(omitted), PanelTone::Muted));
    }
    shown
}
