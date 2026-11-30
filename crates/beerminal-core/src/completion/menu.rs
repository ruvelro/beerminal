//! The list of candidates the user can walk through.

use std::ops::Range;

use super::candidate::Candidate;
use super::engine::Completion;

/// What the user does with the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Next,
    Previous,
    Accept,
    Cancel,
}

/// A change to make to the line: replace `range` with `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
}

/// What an action did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuOutcome {
    /// Show the selected candidate on the line; the menu stays open.
    Preview(Edit),
    /// Apply this and close the menu.
    Close(Edit),
}

/// An open completion menu. It remembers what it wrote on the line so each
/// selection replaces the previous one, and cancelling restores the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionMenu {
    completion: Completion,
    selected: Option<usize>,
    /// Where the word starts on the line.
    start: usize,
    /// What the menu last put there.
    current: String,
    /// What was there before completion started.
    original: String,
}

impl CompletionMenu {
    /// Opens a menu for `completion`. `original` is the text of the line in
    /// `completion.range` when Tab was pressed, and `current` what is there
    /// now (they differ if the shared text was already inserted).
    #[must_use]
    pub fn new(completion: Completion, original: &str, current: &str) -> Self {
        let start = completion.range.start;
        Self {
            completion,
            selected: None,
            start,
            current: current.to_owned(),
            original: original.to_owned(),
        }
    }

    #[must_use]
    pub fn candidates(&self) -> &[Candidate] {
        &self.completion.candidates
    }

    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// The candidates to show when only `rows` fit, with the index of the
    /// first one: a window that keeps the selection visible.
    #[must_use]
    pub fn visible(&self, rows: usize) -> (usize, &[Candidate]) {
        let all = self.candidates();
        let rows = rows.clamp(1, all.len());
        let last_start = all.len() - rows;
        let start = self
            .selected
            .unwrap_or(0)
            .saturating_sub(rows - 1)
            .min(last_start);
        (start, &all[start..start + rows])
    }

    pub fn apply(&mut self, action: MenuAction) -> MenuOutcome {
        let count = self.candidates().len();
        match action {
            MenuAction::Next => self.select(self.selected.map_or(0, |index| (index + 1) % count)),
            MenuAction::Previous => self.select(
                self.selected
                    .map_or(count - 1, |index| (index + count - 1) % count),
            ),
            MenuAction::Cancel => {
                let original = self.original.clone();
                MenuOutcome::Close(self.write(original))
            }
            MenuAction::Accept => {
                // With nothing selected, Enter keeps what is on the line.
                let text = match self.selected {
                    Some(index) => self
                        .completion
                        .replacement(&self.completion.candidates[index], true),
                    None => self.current.clone(),
                };
                MenuOutcome::Close(self.write(text))
            }
        }
    }

    fn select(&mut self, index: usize) -> MenuOutcome {
        self.selected = Some(index);
        let text = self
            .completion
            .replacement(&self.completion.candidates[index], false);
        MenuOutcome::Preview(self.write(text))
    }

    /// Builds the edit that replaces what the menu last wrote with `text`.
    fn write(&mut self, text: String) -> Edit {
        let range = self.start..self.start + self.current.len();
        self.current.clone_from(&text);
        Edit { range, text }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::completion::test_support::FakeFiles;
    use crate::completion::{complete, Environment};
    use std::collections::HashSet;

    /// A menu for `git ch|` (checkout, cherry-pick) plus the line it edits.
    fn menu() -> (CompletionMenu, String) {
        let files = FakeFiles::default();
        let (commands, variables) = (HashSet::new(), Vec::new());
        let env = Environment {
            cwd: None,
            home: None,
            files: &files,
            commands: &commands,
            variables: &variables,
        };
        let line = "git ch".to_owned();
        let completion = complete(&line, line.len(), &env).unwrap();
        (CompletionMenu::new(completion, "ch", "ch"), line)
    }

    fn edit(line: &mut String, outcome: MenuOutcome) -> bool {
        let (MenuOutcome::Preview(edit) | MenuOutcome::Close(edit)) = &outcome;
        line.replace_range(edit.range.clone(), &edit.text);
        matches!(outcome, MenuOutcome::Close(_))
    }

    #[test]
    fn tab_cycles_through_candidates_replacing_the_previous_one() {
        let (mut menu, mut line) = menu();
        assert!(!edit(&mut line, menu.apply(MenuAction::Next)));
        assert_eq!(line, "git checkout");
        edit(&mut line, menu.apply(MenuAction::Next));
        assert_eq!(line, "git cherry-pick");
        edit(&mut line, menu.apply(MenuAction::Next));
        assert_eq!(line, "git checkout", "wraps around");
        edit(&mut line, menu.apply(MenuAction::Previous));
        assert_eq!(line, "git cherry-pick");
    }

    #[test]
    fn accepting_finishes_the_word_and_cancelling_restores_it() {
        let (mut menu, mut line) = menu();
        edit(&mut line, menu.apply(MenuAction::Next));
        assert!(edit(&mut line, menu.apply(MenuAction::Accept)));
        assert_eq!(line, "git checkout ");

        let (mut menu, mut line) = self::menu();
        edit(&mut line, menu.apply(MenuAction::Previous));
        assert_eq!(line, "git cherry-pick");
        assert!(edit(&mut line, menu.apply(MenuAction::Cancel)));
        assert_eq!(line, "git ch");
    }

    #[test]
    fn accepting_with_nothing_selected_keeps_the_line() {
        let (mut menu, mut line) = menu();
        assert!(edit(&mut line, menu.apply(MenuAction::Accept)));
        assert_eq!(line, "git ch");
    }

    #[test]
    fn the_visible_window_follows_the_selection() {
        let (mut menu, _line) = menu();
        assert_eq!(menu.visible(1).0, 0);
        menu.apply(MenuAction::Next);
        menu.apply(MenuAction::Next);
        let (start, shown) = menu.visible(1);
        assert_eq!((start, shown[0].text.as_str()), (1, "cherry-pick"));
        assert_eq!(menu.visible(10).1.len(), 2, "never more than there are");
    }
}
