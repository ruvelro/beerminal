//! The line editor: a buffer plus undo and history browsing.

use super::buffer::LineBuffer;
use super::command::EditorCommand;
use super::words::{argument_end_after, word_end_after};
use crate::highlight::is_incomplete;
use crate::history::HistoryList;

const MAX_UNDO_STEPS: usize = 200;

/// A key the shell itself must receive while the editor keeps running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKey {
    Interrupt,
    EndOfInput,
    ClearScreen,
}

/// What applying a command did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorOutcome {
    Unchanged,
    Changed,
    /// Run this command line.
    Submit(String),
    /// Send this key to the shell; the editor stays active.
    Shell(ShellKey),
    /// The user asked to delete this command from the history.
    RemoveEntry(String),
    OpenSearch,
}

/// Browsing state: which history entry is shown in place of what was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Browsing {
    /// What the user had typed; only entries starting with it are offered.
    typed: LineBuffer,
    /// Position among the matching entries, newest first.
    position: usize,
}

/// The editor shown at the prompt.
#[derive(Debug, Clone, Default)]
pub struct LineEditor {
    buffer: LineBuffer,
    undo: Vec<LineBuffer>,
    redo: Vec<LineBuffer>,
    browsing: Option<Browsing>,
    /// The last change was typing, so further typing joins the same undo step.
    typing: bool,
}

/// How much of the suggestion a key takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Accept {
    /// Up to the next change between letters and punctuation.
    Word,
    /// Up to the next blank: a whole path or option.
    Argument,
    All,
}

impl LineEditor {
    #[must_use]
    pub fn buffer(&self) -> &LineBuffer {
        &self.buffer
    }

    /// Replaces the whole line (used when picking a search result).
    pub fn set_text(&mut self, text: &str) {
        self.remember();
        self.buffer = LineBuffer::with_text(text);
        self.browsing = None;
    }

    /// Replaces part of the line (used by completion).
    pub fn replace(&mut self, range: std::ops::Range<usize>, text: &str) {
        self.remember();
        if self.buffer.replace(range, text) {
            self.browsing = None;
        }
    }

    /// Inserts text that did not come from a key press (paste, composed input).
    pub fn insert(&mut self, text: &str) {
        self.remember();
        self.buffer.insert(text);
        self.browsing = None;
    }

    /// The rest of the most recent matching command, shown dimmed after the cursor.
    #[must_use]
    pub fn suggestion<'a>(&self, history: &'a HistoryList) -> Option<&'a str> {
        let eligible = self.browsing.is_none()
            && self.buffer.cursor_at_end()
            && !self.buffer.text().contains('\n');
        eligible.then(|| history.suggestion(self.buffer.text())).flatten()
    }

    pub fn apply(&mut self, command: EditorCommand, history: &HistoryList) -> EditorOutcome {
        let was_typing = std::mem::take(&mut self.typing);
        match command {
            EditorCommand::Insert(text) => {
                if !was_typing {
                    self.remember();
                }
                self.typing = !text.ends_with(char::is_whitespace);
                self.buffer.insert(&text);
                self.edited()
            }
            EditorCommand::Newline => self.edit(|buffer| {
                buffer.insert("\n");
                true
            }),
            EditorCommand::Submit if is_incomplete(self.buffer.text()) => self.edit(|buffer| {
                buffer.insert("\n");
                true
            }),
            EditorCommand::Submit => EditorOutcome::Submit(self.take_text()),
            EditorCommand::DeleteBack => self.edit(LineBuffer::delete_back),
            EditorCommand::DeleteForward => self.edit(LineBuffer::delete_forward),
            EditorCommand::EndOfInput if self.buffer.is_empty() => {
                EditorOutcome::Shell(ShellKey::EndOfInput)
            }
            EditorCommand::EndOfInput => self.edit(LineBuffer::delete_forward),
            EditorCommand::DeleteWordBack => self.edit(LineBuffer::delete_word_back),
            EditorCommand::KillToLineStart => self.edit(LineBuffer::kill_to_line_start),
            EditorCommand::KillToLineEnd => self.edit(LineBuffer::kill_to_line_end),
            EditorCommand::RemoveEntryOrKill => match &self.browsing {
                Some(_) => EditorOutcome::RemoveEntry(self.buffer.text().to_owned()),
                None => self.edit(LineBuffer::kill_to_line_start),
            },
            EditorCommand::Left => self.moved(LineBuffer::move_left),
            EditorCommand::WordLeft => self.moved(LineBuffer::move_word_left),
            EditorCommand::LineStart => self.moved(LineBuffer::move_line_start),
            EditorCommand::Right => self.right_or_accept(history, Accept::Argument),
            EditorCommand::WordRight => self.right_or_accept(history, Accept::Word),
            EditorCommand::LineEnd => self.end_or_accept(history),
            EditorCommand::Up => self.up(history),
            EditorCommand::Down => self.down(history),
            EditorCommand::Undo => self.step_history(false),
            EditorCommand::Redo => self.step_history(true),
            EditorCommand::Search => EditorOutcome::OpenSearch,
            EditorCommand::Cancel => {
                self.take_text();
                EditorOutcome::Shell(ShellKey::Interrupt)
            }
            EditorCommand::ClearScreen => EditorOutcome::Shell(ShellKey::ClearScreen),
        }
    }

    /// Call after the entry reported by [`EditorOutcome::RemoveEntry`] was
    /// deleted from `history`: shows the entry that took its place.
    pub fn entry_removed(&mut self, history: &HistoryList) {
        let Some(browsing) = self.browsing.take() else {
            return;
        };
        self.show_entry(browsing.typed, browsing.position, history);
    }

    /// Empties the editor, returning what it held.
    fn take_text(&mut self) -> String {
        let text = self.buffer.text().to_owned();
        *self = Self::default();
        text
    }

    fn remember(&mut self) {
        self.push_undo(self.buffer.clone());
        self.redo.clear();
    }

    /// Keeps `step` to go back to, forgetting the oldest beyond the limit.
    fn push_undo(&mut self, step: LineBuffer) {
        if self.undo.last() != Some(&step) {
            self.undo.push(step);
            if self.undo.len() > MAX_UNDO_STEPS {
                self.undo.remove(0);
            }
        }
    }

    /// Runs a modifying operation, recording an undo step if it changed anything.
    fn edit(&mut self, operation: impl FnOnce(&mut LineBuffer) -> bool) -> EditorOutcome {
        let before = self.buffer.clone();
        if !operation(&mut self.buffer) {
            return EditorOutcome::Unchanged;
        }
        self.push_undo(before);
        self.redo.clear();
        self.edited()
    }

    fn edited(&mut self) -> EditorOutcome {
        self.browsing = None;
        EditorOutcome::Changed
    }

    fn moved(&mut self, movement: impl FnOnce(&mut LineBuffer) -> bool) -> EditorOutcome {
        if movement(&mut self.buffer) {
            EditorOutcome::Changed
        } else {
            EditorOutcome::Unchanged
        }
    }

    /// Moves right, or at the end of the line accepts `amount` of the suggestion.
    fn right_or_accept(&mut self, history: &HistoryList, amount: Accept) -> EditorOutcome {
        let Some(suggestion) = self.suggestion(history).map(str::to_owned) else {
            let movement = match amount {
                Accept::Word => LineBuffer::move_word_right,
                Accept::Argument | Accept::All => LineBuffer::move_right,
            };
            return self.moved(movement);
        };
        let accepted = match amount {
            Accept::Word => &suggestion[..word_end_after(&suggestion, 0)],
            Accept::Argument => &suggestion[..argument_end_after(&suggestion, 0)],
            Accept::All => suggestion.as_str(),
        };
        self.remember();
        self.buffer.insert(accepted);
        EditorOutcome::Changed
    }

    fn end_or_accept(&mut self, history: &HistoryList) -> EditorOutcome {
        if self.buffer.cursor_at_end() && self.suggestion(history).is_some() {
            return self.right_or_accept(history, Accept::All);
        }
        self.moved(LineBuffer::move_line_end)
    }

    fn up(&mut self, history: &HistoryList) -> EditorOutcome {
        if self.buffer.move_up() {
            return EditorOutcome::Changed;
        }
        let (typed, position) = match self.browsing.take() {
            Some(browsing) => (browsing.typed, browsing.position + 1),
            None => (self.buffer.clone(), 0),
        };
        self.show_entry(typed, position, history)
    }

    fn down(&mut self, history: &HistoryList) -> EditorOutcome {
        if self.buffer.move_down() {
            return EditorOutcome::Changed;
        }
        match self.browsing.take() {
            None => EditorOutcome::Unchanged,
            Some(Browsing { typed, position: 0 }) => {
                self.buffer = typed;
                EditorOutcome::Changed
            }
            Some(browsing) => self.show_entry(browsing.typed, browsing.position - 1, history),
        }
    }

    /// Shows the `position`-th entry matching `typed`, clamping to the oldest
    /// match; with no match at all, what was typed is restored.
    fn show_entry(
        &mut self,
        typed: LineBuffer,
        position: usize,
        history: &HistoryList,
    ) -> EditorOutcome {
        let matches: Vec<&str> =
            history.starting_with(typed.text()).map(|entry| entry.command.as_str()).collect();
        let Some(last) = matches.len().checked_sub(1) else {
            let changed = self.buffer != typed;
            self.buffer = typed;
            return if changed { EditorOutcome::Changed } else { EditorOutcome::Unchanged };
        };
        let position = position.min(last);
        let entry = LineBuffer::with_text(matches[position]);
        let changed = self.buffer != entry;
        self.buffer = entry;
        self.browsing = Some(Browsing { typed, position });
        if changed {
            EditorOutcome::Changed
        } else {
            EditorOutcome::Unchanged
        }
    }

    fn step_history(&mut self, redo: bool) -> EditorOutcome {
        let (from, to) =
            if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let Some(state) = from.pop() else {
            return EditorOutcome::Unchanged;
        };
        to.push(std::mem::replace(&mut self.buffer, state));
        self.browsing = None;
        EditorOutcome::Changed
    }
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
