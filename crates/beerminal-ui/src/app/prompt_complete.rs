//! Tab completion at the prompt, including asking a remote shell about its files.

use beerminal_core::completion::{
    complete, inline_suggestion, CompletionMenu, Environment, MenuAction, MenuOutcome,
};
use beerminal_core::history::{entries_to_import, parse_zsh_history};
use beerminal_core::keys::{Key, KeyPress, Modifiers, NamedKey};
use beerminal_core::ports::{SessionError, TerminalSession};
use beerminal_core::remote::{encode_request, RemoteFiles};
use beerminal_core::screen::{PanelLine, PanelTone};

use super::messages::{MENU_HINT, MENU_TITLE};
use super::prompt::{Editing, InputMode, PromptController};

/// How many candidates the completion menu shows at a time.
const MENU_ROWS: usize = 8;
/// How many commands of a remote shell's history are imported at most.
const MAX_REMOTE_IMPORT: usize = 2_000;

impl PromptController {
    /// Completes the word under the cursor. Returns `false` if there is
    /// nothing to offer, so the key can be handed to the shell's own completion.
    pub(super) fn complete(&mut self, editing: &mut Editing) -> bool {
        let buffer = editing.editor.buffer();
        let env = Environment {
            cwd: editing.cwd.as_deref(),
            home: self.home.as_deref(),
            files: self.files_for(editing),
            commands: &self.command_names,
            variables: &self.variables,
        };
        let Some(completion) = complete(buffer.text(), buffer.cursor(), &env) else {
            // On a remote machine the answer may just not be known yet: ask,
            // and try again when the remote shell replies.
            let asked = self.collect_queries(editing);
            let waiting = editing.remote.as_ref().is_some_and(RemoteFiles::is_waiting);
            editing.completion_pending = asked || waiting;
            return editing.completion_pending;
        };
        editing.completion_pending = false;
        let range = completion.range.clone();
        let original = buffer.text()[range.clone()].to_owned();
        if let [only] = completion.candidates.as_slice() {
            let text = completion.replacement(only, true);
            editing.editor.replace(range, &text);
            return true;
        }
        // Several candidates: write what they share and let the user choose.
        let current = completion.shared_replacement().unwrap_or_else(|| original.clone());
        if current != original {
            editing.editor.replace(range, &current);
        }
        editing.menu = Some(CompletionMenu::new(completion, &original, &current));
        true
    }

    /// The completion to show dimmed after the cursor: the likeliest way to
    /// finish the argument being typed, on this machine or on a server.
    pub(super) fn inline_completion(&self, editing: &Editing) -> Option<String> {
        let buffer = editing.editor.buffer();
        let text = buffer.text();
        let idle = editing.menu.is_none() && editing.search.is_none();
        if !idle || !buffer.cursor_at_end() || text.is_empty() || text.contains('\n') {
            return None;
        }
        if let Some((line, found)) = editing.inline.borrow().as_ref() {
            if line == text {
                return found.clone();
            }
        }
        let env = Environment {
            cwd: editing.cwd.as_deref(),
            home: self.home_for(editing),
            files: self.files_for(editing),
            commands: &self.command_names,
            variables: &self.variables,
        };
        let history = self.history.list().entries().iter().map(|entry| entry.command.as_str());
        let found = inline_suggestion(text, &env, history);
        *editing.inline.borrow_mut() = Some((text.to_owned(), found.clone()));
        found
    }

    /// Lets the completion menu handle a key. Returns `false` when the menu
    /// is not open or the key is not for it; in that case the menu is closed
    /// and the key continues to the editor.
    pub(super) fn menu_key(&self, editing: &mut Editing, press: &KeyPress) -> bool {
        let Some(menu) = &mut editing.menu else {
            return false;
        };
        let Some(action) = menu_action(press) else {
            editing.menu = None;
            return false;
        };
        match menu.apply(action) {
            MenuOutcome::Preview(edit) => editing.editor.replace(edit.range, &edit.text),
            MenuOutcome::Close(edit) => {
                editing.editor.replace(edit.range, &edit.text);
                editing.menu = None;
            }
        }
        true
    }

    /// Types the pending file queries to the remote shell. Call after
    /// anything that may have looked at remote files (drawing, completing).
    pub(crate) fn send_queries(
        &mut self,
        session: &dyn TerminalSession,
    ) -> Result<(), SessionError> {
        if let InputMode::Editing(mut editing) = std::mem::replace(&mut self.input, InputMode::Raw)
        {
            self.collect_queries(&mut editing);
            self.input = InputMode::Editing(editing);
        } else {
            // No prompt is waiting, so nothing may be typed to the shell.
            self.outbox.clear();
        }
        for request in self.outbox.drain(..) {
            session.write_input(request)?;
        }
        Ok(())
    }

    /// The remote shell answered query `id`: remember it, and finish a
    /// completion that was waiting for it.
    pub(super) fn query_answered(&mut self, id: u64, data: Option<String>) {
        let InputMode::Editing(mut editing) = std::mem::replace(&mut self.input, InputMode::Raw)
        else {
            return;
        };
        let known = editing.remote.as_mut().is_some_and(|remote| remote.answer(id, data));
        // What the server just told may change what is worth offering.
        *editing.inline.borrow_mut() = None;
        self.import_remote_history(&mut editing);
        let ready = editing.remote.as_ref().is_some_and(|remote| !remote.is_waiting());
        if known && ready && editing.completion_pending {
            self.complete(&mut editing);
        }
        self.input = InputMode::Editing(editing);
    }

    /// Imports the remote shell's own history once its file has arrived,
    /// so the arrow keys have something to offer on a server from day one.
    fn import_remote_history(&mut self, editing: &mut Editing) {
        let Some((host, path)) = editing.pending_import.take() else { return };
        let answer = editing.remote.as_ref().and_then(|remote| remote.tail(&path));
        let Some(content) = answer else {
            // Not answered yet: keep waiting.
            editing.pending_import = Some((host, path));
            return;
        };
        let entries = entries_to_import(
            history_lines(content.unwrap_or_default()),
            self.history.redacts(),
            MAX_REMOTE_IMPORT,
        );
        // An unreadable file imports nothing, and is not asked for again.
        let imported = self.history.import(&host, &entries);
        let entered = imported.and_then(|()| self.history.enter_host(&host));
        self.note(entered);
    }

    /// Moves the queries the remote file cache wants into the outbox.
    /// Returns whether there were any.
    fn collect_queries(&mut self, editing: &mut Editing) -> bool {
        let Some(remote) = &mut editing.remote else { return false };
        // Asking for the history file is what makes it be requested.
        if let Some((_, path)) = &editing.pending_import {
            let _ = remote.tail(path);
        }
        let requests = remote.take_requests();
        self.outbox.extend(requests.iter().map(|(id, query)| encode_request(*id, query)));
        !requests.is_empty()
    }
}

/// The commands in a shell history file. The tail of a file may start in
/// the middle of a line, which is dropped, and bash's `#timestamp` lines
/// are not commands.
fn history_lines(content: &str) -> Vec<(String, i64)> {
    let whole = content.split_once('\n').map_or("", |(_, rest)| rest);
    parse_zsh_history(whole.as_bytes())
        .into_iter()
        .filter(|(command, _)| !is_bash_timestamp(command))
        .collect()
}

fn is_bash_timestamp(line: &str) -> bool {
    line.strip_prefix('#')
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
}

pub(super) fn is_plain_tab(press: &KeyPress) -> bool {
    press.key == Key::Named(NamedKey::Tab) && press.modifiers == Modifiers::NONE
}

/// What a key means while the completion menu is open.
fn menu_action(press: &KeyPress) -> Option<MenuAction> {
    let modifiers = press.modifiers;
    if modifiers.control || modifiers.alt || modifiers.command {
        return None;
    }
    match press.key {
        Key::Named(NamedKey::Tab) if modifiers.shift => Some(MenuAction::Previous),
        Key::Named(NamedKey::Tab | NamedKey::Down) => Some(MenuAction::Next),
        Key::Named(NamedKey::Up) => Some(MenuAction::Previous),
        Key::Named(NamedKey::Enter) => Some(MenuAction::Accept),
        Key::Named(NamedKey::Escape) => Some(MenuAction::Cancel),
        _ => None,
    }
}

/// The lines of the completion panel: a window of candidates and a footer.
pub(super) fn menu_lines(menu: &CompletionMenu) -> Vec<PanelLine> {
    let (first, shown) = menu.visible(MENU_ROWS);
    let width = shown.iter().map(|candidate| candidate.text.chars().count()).max().unwrap_or(0);
    let mut lines: Vec<PanelLine> = shown
        .iter()
        .enumerate()
        .map(|(offset, candidate)| {
            let about = candidate.description.as_deref().unwrap_or_default();
            PanelLine {
                text: format!("{:<width$}  {about}", candidate.text),
                selected: menu.selected() == Some(first + offset),
                tone: PanelTone::Normal,
            }
        })
        .collect();
    let footer = format!("{} {MENU_TITLE}   {MENU_HINT}", menu.candidates().len());
    lines.push(PanelLine { text: footer, selected: false, tone: PanelTone::Muted });
    lines
}
