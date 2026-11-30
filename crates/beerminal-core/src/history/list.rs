//! The in-memory history of one host, newest first.

use super::entry::HistoryEntry;

/// Distinct commands, most recently used first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryList {
    entries: Vec<HistoryEntry>,
}

impl HistoryList {
    /// Builds a list from entries already ordered newest first.
    #[must_use]
    pub fn new(entries: Vec<HistoryEntry>) -> Self {
        Self { entries }
    }

    #[must_use]
    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// Adds `entry` as the most recent one, replacing an older use of the same command.
    pub fn record(&mut self, entry: HistoryEntry) {
        self.entries
            .retain(|existing| existing.command != entry.command);
        self.entries.insert(0, entry);
    }

    /// Sets the result of the most recent use of `command`.
    pub fn set_exit_code(&mut self, command: &str, exit_code: i32) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.command == command)
        {
            entry.exit_code = Some(exit_code);
        }
    }

    /// Forgets `command`. Returns whether it was present.
    pub fn remove(&mut self, command: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.command != command);
        self.entries.len() != before
    }

    /// Commands that start with `prefix` (and are longer than it), newest first.
    pub fn starting_with<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a HistoryEntry> {
        self.entries.iter().filter(move |entry| {
            entry.command.len() > prefix.len() && entry.command.starts_with(prefix)
        })
    }

    /// What the most recent command starting with `typed` would add to it.
    #[must_use]
    pub fn suggestion(&self, typed: &str) -> Option<&str> {
        if typed.trim().is_empty() {
            return None;
        }
        self.entries
            .iter()
            .find(|entry| entry.command.len() > typed.len() && entry.command.starts_with(typed))
            .map(|entry| &entry.command[typed.len()..])
    }

    /// Commands containing every word of `query` (ignoring case), newest first.
    #[must_use]
    pub fn search(&self, query: &str, limit: usize) -> Vec<&HistoryEntry> {
        let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.entries
            .iter()
            .filter(|entry| {
                let command = entry.command.to_lowercase();
                terms.iter().all(|term| command.contains(term.as_str()))
            })
            .take(limit)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(commands: &[&str]) -> HistoryList {
        HistoryList::new(
            commands
                .iter()
                .map(|command| HistoryEntry::new(command))
                .collect(),
        )
    }

    fn commands<'a>(entries: impl IntoIterator<Item = &'a HistoryEntry>) -> Vec<&'a str> {
        entries
            .into_iter()
            .map(|entry| entry.command.as_str())
            .collect()
    }

    #[test]
    fn recording_moves_a_repeated_command_to_the_front() {
        let mut history = list(&["git status", "ls", "make"]);
        history.record(HistoryEntry::new("ls"));
        history.record(HistoryEntry::new("pwd"));
        assert_eq!(
            commands(history.entries()),
            ["pwd", "ls", "git status", "make"]
        );
    }

    #[test]
    fn prefix_matches_exclude_the_prefix_itself() {
        let history = list(&["git push", "ls", "git", "git pull"]);
        assert_eq!(
            commands(history.starting_with("git")),
            ["git push", "git pull"]
        );
        assert_eq!(commands(history.starting_with("")).len(), 4);
    }

    #[test]
    fn suggestion_completes_from_the_most_recent_match() {
        let history = list(&["git push origin main", "git pull"]);
        assert_eq!(history.suggestion("git pu"), Some("sh origin main"));
        assert_eq!(history.suggestion("git pul"), Some("l"));
        assert_eq!(history.suggestion("git pull"), None);
        assert_eq!(history.suggestion(""), None);
        assert_eq!(history.suggestion("  "), None);
    }

    #[test]
    fn search_requires_every_term_in_any_order() {
        let history = list(&[
            "docker compose up -d",
            "git log",
            "docker ps",
            "Compose file",
        ]);
        assert_eq!(
            commands(history.search("up docker", 10)),
            ["docker compose up -d"]
        );
        assert_eq!(
            commands(history.search("COMPOSE", 10)),
            ["docker compose up -d", "Compose file"]
        );
        assert_eq!(history.search("", 2).len(), 2);
        assert!(history.search("nada", 10).is_empty());
    }

    #[test]
    fn removal_and_results() {
        let mut history = list(&["rm -rf x", "ls"]);
        history.set_exit_code("ls", 2);
        assert_eq!(history.entries()[1].exit_code, Some(2));
        assert!(history.remove("rm -rf x"));
        assert!(!history.remove("rm -rf x"));
        assert_eq!(commands(history.entries()), ["ls"]);
    }
}
