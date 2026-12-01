//! The prompt: editing the command line in Beerminal instead of in the shell.

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use beerminal_core::completion::CompletionMenu;
use beerminal_core::correction::correct_line;
use beerminal_core::highlight::highlight;
use beerminal_core::history::{
    entries_to_import, format_result, parse_zsh_history, search_action, HistoryList, HistorySearch,
    HistoryService, HostKey, SearchOutcome,
};
use beerminal_core::input::{
    editor_command, overlay_editor, styled_line, EditorCommand, EditorOutcome, LineEditor, ShellKey,
};
use beerminal_core::keys::{encode_key, Key, KeyPress, Modifiers, NamedKey};
use beerminal_core::paste::encode_paste;
use beerminal_core::ports::{
    FileSystem, HistoryError, ScrollRequest, SessionError, TerminalSession,
};
use beerminal_core::remote::RemoteFiles;
use beerminal_core::screen::{overlay_panel, PanelLine, PanelTone, ScreenSnapshot, TerminalModes};
use beerminal_core::shell::{ShellContext, ShellEvent, ShellScope};

use super::lookup::ShellLookup;
use super::messages::{SEARCH_HINT, SEARCH_TITLE};
use super::prompt_complete::{is_plain_tab, menu_lines};

/// Largest shell history file that will be imported.
const MAX_IMPORT_BYTES: u64 = 32 * 1024 * 1024;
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
    /// The previous command with its typo fixed, offered while the line is empty.
    pub(super) correction: Option<String>,
    checked_paths: RefCell<HashMap<String, bool>>,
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
    history: HistoryService,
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
    /// The last failed command with its typo fixed, for the next prompt.
    correction: Option<String>,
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
            correction: None,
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
                self.correction = block
                    .exit_code
                    .and_then(|code| correct_line(&block.command, code, &self.command_names));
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

    /// Draws the edited line, and the search panel if open, over `snapshot`.
    pub(crate) fn overlay(&self, snapshot: &mut ScreenSnapshot) {
        let InputMode::Editing(editing) = &self.input else {
            return;
        };
        if snapshot.modes.alternate_screen {
            return;
        }
        let history = self.history.list();
        let buffer = editing.editor.buffer();
        let lookup = ShellLookup {
            names: &self.command_names,
            files: self.files_for(editing),
            cwd: editing.cwd.as_deref(),
            home: self.home_for(editing),
            checked_paths: &editing.checked_paths,
        };
        let tokens = highlight(buffer.text(), &lookup);
        let correction = editing.correction.as_deref().filter(|_| buffer.text().is_empty());
        let suggestion = editing.editor.suggestion(history).or(correction);
        let (chars, cursor) = styled_line(buffer.text(), buffer.cursor(), &tokens, suggestion);
        overlay_editor(snapshot, &chars, cursor);

        if let Some(menu) = &editing.menu {
            overlay_panel(snapshot, &menu_lines(menu));
        }
        if let Some(search) = &editing.search {
            let now = unix_now();
            let mut lines: Vec<PanelLine> = search
                .results(history)
                .iter()
                .enumerate()
                .rev()
                .map(|(index, entry)| PanelLine {
                    text: format_result(entry, now),
                    selected: index == search.selected(),
                    tone: PanelTone::Normal,
                })
                .collect();
            let title = format!("{SEARCH_TITLE} {}▏   {SEARCH_HINT}", search.query());
            lines.push(PanelLine { text: title, selected: false, tone: PanelTone::Muted });
            overlay_panel(snapshot, &lines);
        }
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
        if let Some(host) = HostKey::from_context(context) {
            let loaded = self.load_history(&host, context);
            self.note(loaded);
        }
        let remote = context.scope == ShellScope::Remote;
        self.input = InputMode::Editing(Box::new(Editing {
            editor: LineEditor::default(),
            search: None,
            menu: None,
            cwd: context.cwd.clone(),
            remote: remote.then(RemoteFiles::default),
            remote_home: context.home.as_deref().filter(|_| remote).map(PathBuf::from),
            completion_pending: false,
            correction: self.correction.take(),
            checked_paths: RefCell::new(HashMap::new()),
        }));
    }

    /// Switches to `host`'s history, importing the shell's own the first time.
    fn load_history(&mut self, host: &HostKey, context: &ShellContext) -> Result<(), HistoryError> {
        // Only this machine's shell has a history file that can be read here.
        if !host.remote && self.history.needs_import(host)? {
            let bytes = context
                .history_file
                .as_deref()
                .and_then(|path| self.files.read(Path::new(path), MAX_IMPORT_BYTES))
                .unwrap_or_default();
            let entries = entries_to_import(
                parse_zsh_history(&bytes),
                self.history.redacts(),
                MAX_IMPORTED_COMMANDS,
            );
            self.history.import(host, &entries)?;
        }
        self.history.enter_host(host)
    }

    /// Applies a key to the line. Returns whether editing continues.
    fn edit_key(
        &mut self,
        editing: &mut Editing,
        press: &KeyPress,
        session: &dyn TerminalSession,
        modes: TerminalModes,
    ) -> Result<bool, SessionError> {
        // The fix for the last typo is offered once: any other key dismisses it.
        let correction = editing.correction.take();
        if is_plain_tab(press) && self.complete(editing) {
            return Ok(true);
        }
        if let Some(fixed) = correction.filter(|_| accepts_correction(editing, press)) {
            editing.editor.insert(&fixed);
            return Ok(true);
        }
        let Some(command) = editor_command(press) else {
            return hand_over(editing, press, session, modes);
        };
        match editing.editor.apply(command, self.history.list()) {
            EditorOutcome::Changed | EditorOutcome::Unchanged => {}
            EditorOutcome::Submit(text) => {
                send_to_shell(session, submission(&text, modes))?;
                return Ok(false);
            }
            EditorOutcome::Shell(key) => send_to_shell(session, vec![shell_key_byte(key)])?,
            EditorOutcome::RemoveEntry(command) => {
                let removed = self.history.remove(&command);
                self.note(removed);
                editing.editor.entry_removed(self.history.list());
            }
            EditorOutcome::OpenSearch => {
                editing.search = Some(HistorySearch::new(editing.editor.buffer().text()));
            }
        }
        Ok(true)
    }

    fn search_key(&mut self, editing: &mut Editing, press: &KeyPress) {
        let (Some(search), Some(action)) = (&mut editing.search, search_action(press)) else {
            return;
        };
        match search.apply(action, self.history.list()) {
            SearchOutcome::Continue => {}
            SearchOutcome::Close => editing.search = None,
            SearchOutcome::Accept(command) => {
                editing.editor.set_text(&command);
                editing.search = None;
            }
            SearchOutcome::Remove(command) => {
                let removed = self.history.remove(&command);
                self.note(removed);
                if let Some(search) = &mut editing.search {
                    search.entry_removed(self.history.list());
                }
            }
        }
    }

    fn note(&mut self, result: Result<(), HistoryError>) {
        if let Err(error) = result {
            self.problem = Some(error);
        }
    }
}

/// Sends input to the shell and returns the view to the live screen.
pub(crate) fn send_to_shell(
    session: &dyn TerminalSession,
    bytes: Vec<u8>,
) -> Result<(), SessionError> {
    if bytes.is_empty() {
        return Ok(());
    }
    session.clear_selection();
    session.scroll(ScrollRequest::Bottom);
    session.write_input(bytes)
}

/// The bytes that run `text`: the shell receives it as a paste followed by Enter.
/// Whether `press` takes the offered correction: moving right on an empty line.
fn accepts_correction(editing: &Editing, press: &KeyPress) -> bool {
    editing.editor.buffer().text().is_empty()
        && matches!(editor_command(press), Some(EditorCommand::Right | EditorCommand::LineEnd))
}

fn submission(text: &str, modes: TerminalModes) -> Vec<u8> {
    let mut bytes =
        if text.is_empty() { Vec::new() } else { encode_paste(text, modes.bracketed_paste) };
    bytes.push(b'\r');
    bytes
}

/// Gives the line and the key to the shell's own line editor, for keys this
/// editor has no use for (Tab, Escape, function keys...). Returns whether
/// editing continues here.
fn hand_over(
    editing: &Editing,
    press: &KeyPress,
    session: &dyn TerminalSession,
    modes: TerminalModes,
) -> Result<bool, SessionError> {
    let Some(key_bytes) = encode_key(press, modes) else {
        // Not a key the shell would receive either; ignore it.
        return Ok(true);
    };
    let buffer = editing.editor.buffer();
    let mut bytes = Vec::new();
    if !buffer.is_empty() {
        bytes.extend(encode_paste(buffer.text(), modes.bracketed_paste));
        // Put the shell's cursor where ours was.
        let left =
            KeyPress { key: Key::Named(NamedKey::Left), modifiers: Modifiers::NONE, text: None };
        let behind = buffer.text()[buffer.cursor()..].chars().count();
        if let Some(left_bytes) = encode_key(&left, modes) {
            bytes.extend(left_bytes.repeat(behind));
        }
    }
    bytes.extend(key_bytes);
    send_to_shell(session, bytes)?;
    Ok(false)
}

fn shell_key_byte(key: ShellKey) -> u8 {
    match key {
        ShellKey::Interrupt => 0x03,
        ShellKey::EndOfInput => 0x04,
        ShellKey::ClearScreen => 0x0c,
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
}
