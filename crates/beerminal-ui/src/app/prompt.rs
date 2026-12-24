//! The prompt: editing the command line in Beerminal instead of in the shell.

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use beerminal_core::completion::CompletionMenu;
use beerminal_core::history::{
    entries_to_import, parse_zsh_history, HistoryList, HistorySearch, HistoryService, HostKey,
};
use beerminal_core::input::LineEditor;
use beerminal_core::keys::KeyPress;
use beerminal_core::ports::{FileSystem, HistoryError, SessionError, TerminalSession};
use beerminal_core::remote::RemoteFiles;
use beerminal_core::screen::TerminalModes;
use beerminal_core::shell::{ShellContext, ShellEvent, ShellScope};

use super::prompt_keys::unix_now;
use super::prompt_offer::Offer;

/// How much of the end of the shell's history file is read to import it.
const MAX_IMPORT_BYTES: u64 = 8 * 1024 * 1024;
/// How many of its newest commands are imported.
const MAX_IMPORTED_COMMANDS: usize = 5_000;

/// Who handles the keyboard.
pub(crate) enum InputMode {
    /// Keys go straight to the program, as in a classic terminal.
    Raw,
    /// A prompt is waiting and the line is edited here.
    Editing(Box<Editing>),
}

/// State of the line being edited at a prompt.
pub(crate) struct Editing {
    pub(super) editor: LineEditor,
    pub(super) search: Option<HistorySearch>,
    /// The open completion menu, if any.
    pub(super) menu: Option<CompletionMenu>,
    pub(super) cwd: Option<String>,
    /// For a shell on another machine: what is known of that machine's
    /// files. Its paths are never looked up on this one.
    pub(super) remote: Option<RemoteFiles>,
    /// The shell's home directory, when it is not this machine's.
    pub(super) remote_home: Option<PathBuf>,
    /// Tab was pressed and the answer depends on queries still in flight.
    pub(super) completion_pending: bool,
    /// A remote shell's history file still to be imported, once it arrives.
    pub(super) pending_import: Option<(HostKey, PathBuf)>,
    /// What the previous command suggests typing now, offered while the line is empty.
    pub(super) offer: Option<Offer>,
    pub(super) checked_paths: RefCell<HashMap<String, bool>>,
    /// The inline completion worked out for a text of the line, so that
    /// drawing the same line again does not list directories again.
    pub(super) inline: RefCell<Option<(String, Option<String>)>>,
}

/// What the prompt did with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyResult {
    /// No line is being edited; the key belongs to the program.
    NotEditing,
    /// The line or the search changed and must be redrawn.
    Edited,
    /// The line was sent to the shell, whose output will redraw the screen.
    SentToShell,
}

/// The prompt's behaviour, independent of any window: it turns shell events
/// and key presses into edits, history updates and input for the shell.
pub(crate) struct PromptController {
    pub(super) input: InputMode,
    pub(super) history: HistoryService,
    pub(super) files: Arc<dyn FileSystem>,
    pub(super) home: Option<PathBuf>,
    /// Names the shell accepts as commands, for highlighting.
    pub(super) command_names: HashSet<String>,
    /// Names of the shell's variables, for completion.
    pub(super) variables: Vec<String>,
    /// File queries waiting to be typed to the remote shell.
    pub(super) outbox: Vec<Vec<u8>>,
    /// A storage failure not yet shown to the user.
    problem: Option<HistoryError>,
    /// What the last command suggests typing at the next prompt.
    offer: Option<Offer>,
}

impl PromptController {
    pub(crate) fn new(
        history: HistoryService,
        files: Arc<dyn FileSystem>,
        home: Option<PathBuf>,
    ) -> Self {
        Self {
            input: InputMode::Raw,
            history,
            files,
            home,
            command_names: HashSet::new(),
            variables: Vec::new(),
            outbox: Vec::new(),
            problem: None,
            offer: None,
        }
    }

    pub(crate) fn set_redaction(&mut self, redact_secrets: bool) {
        self.history.set_redaction(redact_secrets);
    }

    /// The text of the line being edited, if one is.
    #[cfg(test)]
    pub(crate) fn line(&self) -> Option<&str> {
        match &self.input {
            InputMode::Editing(editing) => Some(editing.editor.buffer().text()),
            InputMode::Raw => None,
        }
    }

    /// The history of the shell the prompt belongs to.
    pub(crate) fn history(&self) -> &HistoryList {
        self.history.list()
    }

    /// The history failure that happened since the last call, if any.
    pub(crate) fn take_problem(&mut self) -> Option<HistoryError> {
        self.problem.take()
    }

    /// Reacts to a change in the shell's state. `editor_enabled` says
    /// whether lines are edited here at all.
    pub(crate) fn shell_event(&mut self, event: ShellEvent, editor_enabled: bool) {
        match event {
            ShellEvent::PromptReady(context) if editor_enabled => self.prompt_ready(&context),
            ShellEvent::PromptReady(_) => self.input = InputMode::Raw,
            ShellEvent::CommandStarted(block) => {
                self.input = InputMode::Raw;
                let stored = self.history.command_started(&block, unix_now());
                self.note(stored);
            }
            ShellEvent::CommandFinished(block) => {
                self.offer = block
                    .exit_code
                    .and_then(|code| Offer::after(&block.command, code, &self.command_names));
                let stored = self.history.command_finished(&block);
                self.note(stored);
            }
            ShellEvent::QueryAnswered { id, data } => self.query_answered(id, data),
            // Deciding about remote shells needs the user; the window handles it.
            ShellEvent::RemoteRequested { .. } => {}
            ShellEvent::NamesChanged { commands, variables } => {
                self.command_names = commands.into_iter().collect();
                self.variables = variables;
            }
        }
    }

    /// Inserts text that did not come from a key press (paste, composed
    /// characters) into the line being edited. Returns `false` when no line
    /// is being edited and the text must go to the program instead.
    pub(crate) fn insert_text(&mut self, text: &str) -> bool {
        let InputMode::Editing(editing) = &mut self.input else {
            return false;
        };
        // Nothing runs until Enter is pressed, so pasting needs no confirmation here.
        if editing.search.is_none() {
            editing.editor.insert(text);
        }
        true
    }

    /// Lets the line editor handle a key.
    pub(crate) fn key(
        &mut self,
        press: &KeyPress,
        session: &dyn TerminalSession,
        modes: TerminalModes,
    ) -> Result<KeyResult, SessionError> {
        let InputMode::Editing(mut editing) = std::mem::replace(&mut self.input, InputMode::Raw)
        else {
            return Ok(KeyResult::NotEditing);
        };
        if modes.alternate_screen {
            // A full-screen program is running; it owns the keyboard.
            return Ok(KeyResult::NotEditing);
        }
        editing.completion_pending = false;
        if self.menu_key(&mut editing, press) {
            self.input = InputMode::Editing(editing);
            return Ok(KeyResult::Edited);
        }
        let keep_editing = if editing.search.is_some() {
            self.search_key(&mut editing, press);
            true
        } else {
            self.edit_key(&mut editing, press, session, modes)?
        };
        if !keep_editing {
            return Ok(KeyResult::SentToShell);
        }
        self.input = InputMode::Editing(editing);
        Ok(KeyResult::Edited)
    }

    /// This machine's file system.
    pub(crate) fn local_files(&self) -> &dyn FileSystem {
        self.files.as_ref()
    }

    /// The file system to consult for the shell being edited: this machine's
    /// for a local shell, the answers of the remote shell otherwise.
    pub(super) fn files_for<'a>(&'a self, editing: &'a Editing) -> &'a dyn FileSystem {
        match &editing.remote {
            Some(remote) => remote,
            None => self.files.as_ref(),
        }
    }

    /// The home directory of the shell being edited.
    pub(super) fn home_for<'a>(&'a self, editing: &'a Editing) -> Option<&'a Path> {
        match &editing.remote {
            Some(_) => editing.remote_home.as_deref(),
            None => self.home.as_deref(),
        }
    }

    fn prompt_ready(&mut self, context: &ShellContext) {
        let host = HostKey::from_context(context);
        if let Some(host) = &host {
            let loaded = self.load_history(host, context);
            self.note(loaded);
        }
        let remote = context.scope == ShellScope::Remote;
        let pending_import =
            host.filter(|_| remote).and_then(|host| self.remote_import(host, context));
        self.input = InputMode::Editing(Box::new(Editing {
            editor: LineEditor::default(),
            search: None,
            menu: None,
            cwd: context.cwd.clone(),
            remote: remote.then(RemoteFiles::default),
            remote_home: context.home.as_deref().filter(|_| remote).map(PathBuf::from),
            completion_pending: false,
            pending_import,
            offer: self.offer.take(),
            checked_paths: RefCell::new(HashMap::new()),
            inline: RefCell::new(None),
        }));
    }

    /// The history file of a remote shell whose history was never imported.
    fn remote_import(
        &mut self,
        host: HostKey,
        context: &ShellContext,
    ) -> Option<(HostKey, PathBuf)> {
        let path = context.history_file.as_deref().filter(|path| path.starts_with('/'))?;
        let needed = self.history.needs_import(&host);
        let needed = needed.map_err(|error| self.problem = Some(error)).unwrap_or(false);
        needed.then(|| (host, PathBuf::from(path)))
    }

    /// Switches to `host`'s history, importing the shell's own the first time.
    fn load_history(&mut self, host: &HostKey, context: &ShellContext) -> Result<(), HistoryError> {
        // Only this machine's shell has a history file that can be read here.
        if !host.remote && self.history.needs_import(host)? {
            let file = context.history_file.as_deref().map(Path::new);
            match file.map(|path| self.files.read_tail(path, MAX_IMPORT_BYTES)) {
                // Not read this time (missing, or the disk did not answer):
                // nothing is recorded, so the next launch tries again.
                Some(None) => self.history.skip_import(host),
                read => {
                    let bytes = read.flatten().unwrap_or_default();
                    let entries = entries_to_import(
                        parse_zsh_history(&bytes),
                        self.history.redacts(),
                        MAX_IMPORTED_COMMANDS,
                    );
                    self.history.import(host, &entries)?;
                }
            }
        }
        self.history.enter_host(host)
    }

    pub(super) fn note(&mut self, result: Result<(), HistoryError>) {
        if let Err(error) = result {
            self.problem = Some(error);
        }
    }
}
