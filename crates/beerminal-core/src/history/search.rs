//! Interactive search through the history.

use super::entry::HistoryEntry;
use super::list::HistoryList;
use crate::keys::{Key, KeyPress, NamedKey};

/// How many results are offered at a time.
pub const MAX_RESULTS: usize = 8;

/// What a key press means while searching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchAction {
    Type(String),
    DeleteBack,
    /// Move to an older result.
    Older,
    /// Move to a newer result.
    Newer,
    Accept,
    Close,
    /// Delete the selected command from the history.
    Remove,
}

/// What applying an action did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchOutcome {
    Continue,
    /// Put this command on the line.
    Accept(String),
    Close,
    Remove(String),
}

/// State of an ongoing search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistorySearch {
    query: String,
    /// Index into the results; `0` is the most recent match.
    selected: usize,
}

impl HistorySearch {
    #[must_use]
    pub fn new(query: &str) -> Self {
        Self {
            query: query.to_owned(),
            selected: 0,
        }
    }

    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    #[must_use]
    pub fn results<'a>(&self, history: &'a HistoryList) -> Vec<&'a HistoryEntry> {
        history.search(&self.query, MAX_RESULTS)
    }

    pub fn apply(&mut self, action: SearchAction, history: &HistoryList) -> SearchOutcome {
        let results = self.results(history);
        match action {
            SearchAction::Type(text) => {
                self.query
                    .extend(text.chars().filter(|ch| !ch.is_control()));
                self.selected = 0;
            }
            SearchAction::DeleteBack => {
                self.query.pop();
                self.selected = 0;
            }
            SearchAction::Older => {
                self.selected = (self.selected + 1).min(results.len().saturating_sub(1));
            }
            SearchAction::Newer => self.selected = self.selected.saturating_sub(1),
            SearchAction::Close => return SearchOutcome::Close,
            SearchAction::Accept => {
                return results
                    .get(self.selected)
                    .map_or(SearchOutcome::Close, |entry| {
                        SearchOutcome::Accept(entry.command.clone())
                    });
            }
            SearchAction::Remove => {
                return results
                    .get(self.selected)
                    .map_or(SearchOutcome::Continue, |entry| {
                        SearchOutcome::Remove(entry.command.clone())
                    });
            }
        }
        SearchOutcome::Continue
    }

    /// Call after a result was deleted, so the selection stays in range.
    pub fn entry_removed(&mut self, history: &HistoryList) {
        self.selected = self
            .selected
            .min(self.results(history).len().saturating_sub(1));
    }
}

/// Maps a key press to a search action; keys without meaning are ignored.
#[must_use]
pub fn search_action(press: &KeyPress) -> Option<SearchAction> {
    let modifiers = press.modifiers;
    match press.key {
        Key::Named(NamedKey::Enter) => Some(SearchAction::Accept),
        Key::Named(NamedKey::Escape) => Some(SearchAction::Close),
        Key::Named(NamedKey::Backspace) if modifiers.command => Some(SearchAction::Remove),
        Key::Named(NamedKey::Backspace) => Some(SearchAction::DeleteBack),
        Key::Named(NamedKey::Up) => Some(SearchAction::Older),
        Key::Named(NamedKey::Down) => Some(SearchAction::Newer),
        Key::Char(ch) if modifiers.control => match ch.to_ascii_lowercase() {
            'r' | 'p' => Some(SearchAction::Older),
            's' | 'n' => Some(SearchAction::Newer),
            'c' | 'g' => Some(SearchAction::Close),
            'h' => Some(SearchAction::DeleteBack),
            _ => None,
        },
        Key::Char(_) if modifiers.command => None,
        Key::Char(_) => press
            .text
            .clone()
            .filter(|text| !text.is_empty())
            .map(SearchAction::Type),
        Key::Named(_) => None,
    }
}

/// One result as a line of text: outcome mark, age and command.
#[must_use]
pub fn format_result(entry: &HistoryEntry, now: i64) -> String {
    let mark = match entry.exit_code {
        Some(0) => '✓',
        Some(_) => '✗',
        None => '·',
    };
    let command = entry.command.replace('\n', " ⏎ ");
    format!("{mark} {:>4}  {command}", age(entry.started_at, now))
}

/// A compact age such as `5m`, `3h` or `12d`; empty when the time is unknown.
fn age(started_at: i64, now: i64) -> String {
    if started_at <= 0 || now < started_at {
        return String::new();
    }
    let seconds = now - started_at;
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3_599 => format!("{}m", seconds / 60),
        3_600..=86_399 => format!("{}h", seconds / 3_600),
        86_400..=31_535_999 => format!("{}d", seconds / 86_400),
        _ => format!("{}a", seconds / 31_536_000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Modifiers;

    fn history() -> HistoryList {
        let commands = ["docker ps", "git push", "docker compose up", "ls"];
        HistoryList::new(
            commands
                .iter()
                .map(|command| HistoryEntry::new(command))
                .collect(),
        )
    }

    #[test]
    fn typing_filters_and_resets_the_selection() {
        let history = history();
        let mut search = HistorySearch::default();
        assert_eq!(search.results(&history).len(), 4);
        search.apply(SearchAction::Older, &history);
        search.apply(SearchAction::Type("dock".to_owned()), &history);
        assert_eq!(search.selected(), 0);
        assert_eq!(search.results(&history).len(), 2);
        search.apply(SearchAction::DeleteBack, &history);
        assert_eq!(search.query(), "doc");
    }

    #[test]
    fn selection_moves_within_the_results() {
        let history = history();
        let mut search = HistorySearch::new("docker");
        search.apply(SearchAction::Older, &history);
        search.apply(SearchAction::Older, &history);
        assert_eq!(search.selected(), 1);
        let accepted = search.apply(SearchAction::Accept, &history);
        assert_eq!(
            accepted,
            SearchOutcome::Accept("docker compose up".to_owned())
        );
        search.apply(SearchAction::Newer, &history);
        search.apply(SearchAction::Newer, &history);
        assert_eq!(search.selected(), 0);
    }

    #[test]
    fn accepting_or_removing_with_no_results_is_harmless() {
        let history = history();
        let mut search = HistorySearch::new("nada");
        assert_eq!(
            search.apply(SearchAction::Accept, &history),
            SearchOutcome::Close
        );
        assert_eq!(
            search.apply(SearchAction::Remove, &history),
            SearchOutcome::Continue
        );
    }

    #[test]
    fn removal_reports_the_command_and_keeps_the_selection_valid() {
        let mut history = history();
        let mut search = HistorySearch::new("docker");
        search.apply(SearchAction::Older, &history);
        let outcome = search.apply(SearchAction::Remove, &history);
        assert_eq!(
            outcome,
            SearchOutcome::Remove("docker compose up".to_owned())
        );
        history.remove("docker compose up");
        search.entry_removed(&history);
        assert_eq!(search.selected(), 0);
    }

    #[test]
    fn keys_map_to_actions() {
        let press = |key, modifiers| KeyPress {
            key,
            modifiers,
            text: None,
        };
        let control = Modifiers {
            control: true,
            ..Modifiers::NONE
        };
        let command = Modifiers {
            command: true,
            ..Modifiers::NONE
        };
        assert_eq!(
            search_action(&press(Key::Char('r'), control)),
            Some(SearchAction::Older)
        );
        assert_eq!(
            search_action(&press(Key::Named(NamedKey::Escape), Modifiers::NONE)),
            Some(SearchAction::Close)
        );
        assert_eq!(
            search_action(&press(Key::Named(NamedKey::Backspace), command)),
            Some(SearchAction::Remove)
        );
        let typed = KeyPress {
            key: Key::Char('a'),
            modifiers: Modifiers::NONE,
            text: Some("a".into()),
        };
        assert_eq!(
            search_action(&typed),
            Some(SearchAction::Type("a".to_owned()))
        );
        assert_eq!(
            search_action(&press(Key::Named(NamedKey::Tab), Modifiers::NONE)),
            None
        );
    }

    #[test]
    fn results_show_outcome_and_age() {
        let mut entry = HistoryEntry::new("make\ntest");
        entry.exit_code = Some(2);
        entry.started_at = 1_000;
        assert_eq!(format_result(&entry, 1_000 + 7_200), "✗   2h  make ⏎ test");
        entry.exit_code = Some(0);
        entry.started_at = 0;
        assert_eq!(format_result(&entry, 5_000), "✓       make ⏎ test");
        assert_eq!(age(1, 50), "49s");
        assert_eq!(age(1, 400 * 86_400), "1a");
    }
}
