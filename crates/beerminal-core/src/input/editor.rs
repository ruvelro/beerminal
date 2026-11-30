//! The line editor: a buffer plus undo and history browsing.

use super::buffer::LineBuffer;
use super::command::EditorCommand;
use super::words::word_end_after;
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
        eligible
            .then(|| history.suggestion(self.buffer.text()))
            .flatten()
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
            EditorCommand::Right => self.right_or_accept(history, false),
            EditorCommand::WordRight => self.right_or_accept(history, true),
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
        if self.undo.last() != Some(&self.buffer) {
            self.undo.push(self.buffer.clone());
            if self.undo.len() > MAX_UNDO_STEPS {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
    }

    /// Runs a modifying operation, recording an undo step if it changed anything.
    fn edit(&mut self, operation: impl FnOnce(&mut LineBuffer) -> bool) -> EditorOutcome {
        let before = self.buffer.clone();
        if !operation(&mut self.buffer) {
            return EditorOutcome::Unchanged;
        }
        if self.undo.last() != Some(&before) {
            self.undo.push(before);
        }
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

    /// Moves right, or at the end of the line accepts the suggestion
    /// (one word of it when `word` is set).
    fn right_or_accept(&mut self, history: &HistoryList, word: bool) -> EditorOutcome {
        let Some(suggestion) = self.suggestion(history).map(str::to_owned) else {
            let movement = if word {
                LineBuffer::move_word_right
            } else {
                LineBuffer::move_right
            };
            return self.moved(movement);
        };
        let accepted = if word {
            &suggestion[..word_end_after(&suggestion, 0)]
        } else {
            suggestion.as_str()
        };
        self.remember();
        self.buffer.insert(accepted);
        EditorOutcome::Changed
    }

    fn end_or_accept(&mut self, history: &HistoryList) -> EditorOutcome {
        if self.buffer.cursor_at_end() && self.suggestion(history).is_some() {
            return self.right_or_accept(history, false);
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
        let matches: Vec<&str> = history
            .starting_with(typed.text())
            .map(|entry| entry.command.as_str())
            .collect();
        let Some(last) = matches.len().checked_sub(1) else {
            let changed = self.buffer != typed;
            self.buffer = typed;
            return if changed {
                EditorOutcome::Changed
            } else {
                EditorOutcome::Unchanged
            };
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
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some(state) = from.pop() else {
            return EditorOutcome::Unchanged;
        };
        to.push(std::mem::replace(&mut self.buffer, state));
        self.browsing = None;
        EditorOutcome::Changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::HistoryEntry;

    fn history(commands: &[&str]) -> HistoryList {
        HistoryList::new(
            commands
                .iter()
                .map(|command| HistoryEntry::new(command))
                .collect(),
        )
    }

    fn typed(editor: &mut LineEditor, text: &str, history: &HistoryList) {
        for ch in text.chars() {
            editor.apply(EditorCommand::Insert(ch.to_string()), history);
        }
    }

    #[test]
    fn submit_returns_the_line_and_resets() {
        let (mut editor, history) = (LineEditor::default(), history(&[]));
        typed(&mut editor, "ls -la", &history);
        assert_eq!(
            editor.apply(EditorCommand::Submit, &history),
            EditorOutcome::Submit("ls -la".into())
        );
        assert!(editor.buffer().is_empty());
        assert_eq!(
            editor.apply(EditorCommand::Submit, &history),
            EditorOutcome::Submit(String::new())
        );
    }

    #[test]
    fn incomplete_lines_continue_instead_of_running() {
        let (mut editor, history) = (LineEditor::default(), history(&[]));
        typed(&mut editor, "echo 'hola", &history);
        assert_eq!(
            editor.apply(EditorCommand::Submit, &history),
            EditorOutcome::Changed
        );
        typed(&mut editor, "mundo'", &history);
        let expected = EditorOutcome::Submit("echo 'hola\nmundo'".into());
        assert_eq!(editor.apply(EditorCommand::Submit, &history), expected);
    }

    #[test]
    fn up_and_down_browse_matching_history() {
        let history = history(&["git push", "ls", "git pull", "git status"]);
        let mut editor = LineEditor::default();
        typed(&mut editor, "git", &history);
        editor.apply(EditorCommand::Up, &history);
        assert_eq!(editor.buffer().text(), "git push");
        editor.apply(EditorCommand::Up, &history);
        assert_eq!(editor.buffer().text(), "git pull");
        editor.apply(EditorCommand::Up, &history);
        editor.apply(EditorCommand::Up, &history);
        assert_eq!(
            editor.buffer().text(),
            "git status",
            "stops at the oldest match"
        );
        editor.apply(EditorCommand::Down, &history);
        editor.apply(EditorCommand::Down, &history);
        editor.apply(EditorCommand::Down, &history);
        assert_eq!(editor.buffer().text(), "git", "back to what was typed");
        assert_eq!(
            editor.apply(EditorCommand::Down, &history),
            EditorOutcome::Unchanged
        );
    }

    #[test]
    fn browsing_with_nothing_typed_walks_the_whole_history() {
        let history = history(&["b", "a"]);
        let mut editor = LineEditor::default();
        editor.apply(EditorCommand::Up, &history);
        editor.apply(EditorCommand::Up, &history);
        assert_eq!(editor.buffer().text(), "a");
        assert_eq!(
            editor.apply(EditorCommand::Up, &LineEditor::default_history()),
            EditorOutcome::Changed
        );
    }

    #[test]
    fn suggestion_is_offered_and_accepted() {
        let history = history(&["git push origin main"]);
        let mut editor = LineEditor::default();
        typed(&mut editor, "git p", &history);
        assert_eq!(editor.suggestion(&history), Some("ush origin main"));
        editor.apply(EditorCommand::WordRight, &history);
        assert_eq!(editor.buffer().text(), "git push");
        editor.apply(EditorCommand::Right, &history);
        assert_eq!(editor.buffer().text(), "git push origin main");
        assert_eq!(editor.suggestion(&history), None);
    }

    #[test]
    fn no_suggestion_when_the_cursor_is_not_at_the_end() {
        let history = history(&["git push"]);
        let mut editor = LineEditor::default();
        typed(&mut editor, "git", &history);
        editor.apply(EditorCommand::Left, &history);
        assert_eq!(editor.suggestion(&history), None);
        assert_eq!(
            editor.apply(EditorCommand::Right, &history),
            EditorOutcome::Changed
        );
        assert_eq!(editor.buffer().text(), "git");
    }

    #[test]
    fn undo_and_redo_group_typed_words() {
        let (mut editor, history) = (LineEditor::default(), history(&[]));
        typed(&mut editor, "git status", &history);
        editor.apply(EditorCommand::Undo, &history);
        assert_eq!(editor.buffer().text(), "git ");
        editor.apply(EditorCommand::Undo, &history);
        assert_eq!(editor.buffer().text(), "");
        assert_eq!(
            editor.apply(EditorCommand::Undo, &history),
            EditorOutcome::Unchanged
        );
        editor.apply(EditorCommand::Redo, &history);
        editor.apply(EditorCommand::Redo, &history);
        assert_eq!(editor.buffer().text(), "git status");
        editor.apply(EditorCommand::DeleteWordBack, &history);
        editor.apply(EditorCommand::Undo, &history);
        assert_eq!(editor.buffer().text(), "git status");
    }

    #[test]
    fn removing_the_browsed_entry_shows_the_next_one() {
        let mut history = history(&["secreto 1", "secreto 2", "ls"]);
        let mut editor = LineEditor::default();
        typed(&mut editor, "sec", &history);
        editor.apply(EditorCommand::Up, &history);
        let outcome = editor.apply(EditorCommand::RemoveEntryOrKill, &history);
        assert_eq!(outcome, EditorOutcome::RemoveEntry("secreto 1".into()));
        history.remove("secreto 1");
        editor.entry_removed(&history);
        assert_eq!(editor.buffer().text(), "secreto 2");
        history.remove("secreto 2");
        editor.entry_removed(&history);
        assert_eq!(editor.buffer().text(), "sec");
    }

    #[test]
    fn command_backspace_kills_the_line_when_not_browsing() {
        let (mut editor, history) = (LineEditor::default(), history(&["x"]));
        typed(&mut editor, "abc", &history);
        assert_eq!(
            editor.apply(EditorCommand::RemoveEntryOrKill, &history),
            EditorOutcome::Changed
        );
        assert!(editor.buffer().is_empty());
    }

    #[test]
    fn shell_keys() {
        let (mut editor, history) = (LineEditor::default(), history(&[]));
        assert_eq!(
            editor.apply(EditorCommand::EndOfInput, &history),
            EditorOutcome::Shell(ShellKey::EndOfInput)
        );
        typed(&mut editor, "abc", &history);
        assert_eq!(
            editor.apply(EditorCommand::Cancel, &history),
            EditorOutcome::Shell(ShellKey::Interrupt)
        );
        assert!(editor.buffer().is_empty());
        assert_eq!(
            editor.apply(EditorCommand::ClearScreen, &history),
            EditorOutcome::Shell(ShellKey::ClearScreen)
        );
    }

    impl LineEditor {
        fn default_history() -> HistoryList {
            HistoryList::default()
        }
    }
}
