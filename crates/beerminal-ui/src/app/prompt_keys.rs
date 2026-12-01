//! Keys of the line editor and of the history search.

use std::time::{SystemTime, UNIX_EPOCH};

use beerminal_core::history::{search_action, HistorySearch, SearchOutcome};
use beerminal_core::input::{editor_command, EditorCommand, EditorOutcome, ShellKey};
use beerminal_core::keys::{encode_key, Key, KeyPress, Modifiers, NamedKey};
use beerminal_core::paste::encode_paste;
use beerminal_core::ports::{ScrollRequest, SessionError, TerminalSession};
use beerminal_core::screen::TerminalModes;

use super::prompt::{Editing, PromptController};
use super::prompt_complete::is_plain_tab;

impl PromptController {
    /// Applies a key to the line. Returns whether editing continues.
    pub(super) fn edit_key(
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
        if accepts_suggestion(press) && editing.editor.suggestion(self.history.list()).is_none() {
            if let Some(rest) = self.inline_completion(editing) {
                editing.editor.insert(&rest);
                return Ok(true);
            }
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

    pub(super) fn search_key(&mut self, editing: &mut Editing, press: &KeyPress) {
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
    editing.editor.buffer().text().is_empty() && accepts_suggestion(press)
}

/// Whether `press` is one of the keys that take what is shown dimmed.
fn accepts_suggestion(press: &KeyPress) -> bool {
    matches!(editor_command(press), Some(EditorCommand::Right | EditorCommand::LineEnd))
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

pub(super) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
}
