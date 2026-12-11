//! The open tabs and their panes, kept in a small text file between launches.

use crate::atomic_write::{write_atomically, Access};
use std::fs;
use std::path::{Path, PathBuf};

use beerminal_core::ports::{SavedTab, WindowStateStore};
use beerminal_core::screen::SplitDirection;

use crate::text_file::{read_text_file, TextFile};

/// Terminals remembered at most, counting every pane.
const MAX_TERMINALS: usize = 20;
/// Before the directory of a pane to the right of the one in the line above.
const RIGHT: char = '|';
/// Before the directory of a pane below the one in the line above.
const BELOW: char = '-';

/// Stores one directory per line: a tab, or after `|` or `-` another pane
/// of the tab above. Directories whose name has a line break cannot be
/// represented and are left out.
#[derive(Debug, Clone)]
pub struct FileWindowState {
    path: PathBuf,
}

impl FileWindowState {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn write(&self, content: &str) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        write_atomically(&self.path, content.as_bytes(), Access::Private)
    }
}

impl WindowStateStore for FileWindowState {
    fn load(&self) -> Vec<SavedTab> {
        let TextFile::Content(content) = read_text_file(&self.path) else {
            return Vec::new();
        };
        let mut tabs: Vec<SavedTab> = Vec::new();
        for line in content.lines().take(MAX_TERMINALS) {
            let (direction, directory) = match line.strip_prefix(RIGHT) {
                Some(rest) => (Some(SplitDirection::SideBySide), rest),
                None => match line.strip_prefix(BELOW) {
                    Some(rest) => (Some(SplitDirection::Stacked), rest),
                    None => (None, line),
                },
            };
            let directory = Path::new(directory);
            if !directory.is_absolute() {
                continue;
            }
            match (direction, tabs.last_mut()) {
                (Some(direction), Some(tab)) => {
                    tab.direction = direction;
                    tab.directories.push(directory.to_path_buf());
                }
                _ => tabs.push(SavedTab::single(directory.to_path_buf())),
            }
        }
        tabs
    }

    fn save(&self, tabs: &[SavedTab]) {
        let mut lines = Vec::new();
        for tab in tabs {
            let mark = match tab.direction {
                SplitDirection::SideBySide => RIGHT,
                SplitDirection::Stacked => BELOW,
            };
            let directories = tab
                .directories
                .iter()
                .filter_map(|directory| directory.to_str())
                .filter(|directory| !directory.contains(['\n', '\r']));
            for (place, directory) in directories.enumerate() {
                lines.push(if place == 0 {
                    directory.to_owned()
                } else {
                    format!("{mark}{directory}")
                });
            }
        }
        lines.truncate(MAX_TERMINALS);
        // Losing the state only means starting with one tab next time.
        let _ = self.write(&(lines.join("\n") + "\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single(directory: &str) -> SavedTab {
        SavedTab::single(PathBuf::from(directory))
    }

    #[test]
    fn tabs_survive_a_round_trip_and_bad_content_is_ignored() {
        let dir = std::env::temp_dir().join(format!("beerminal-state-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = FileWindowState::new(dir.join("sub").join("window"));
        assert!(store.load().is_empty(), "nothing saved yet");

        store.save(&[single("/tmp"), single("/con\nsalto"), single("/Users/x y")]);
        assert_eq!(store.load(), [single("/tmp"), single("/Users/x y")]);

        fs::write(dir.join("sub").join("window"), "relativa\n\n/abs\n").unwrap();
        assert_eq!(store.load(), [single("/abs")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_panes_of_a_tab_are_remembered_with_their_direction() {
        let dir = std::env::temp_dir().join(format!("beerminal-panes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = FileWindowState::new(dir.join("window"));
        let stacked = SavedTab {
            directories: vec![PathBuf::from("/a"), PathBuf::from("/b"), PathBuf::from("/c")],
            direction: SplitDirection::Stacked,
        };
        let beside = SavedTab {
            directories: vec![PathBuf::from("/d"), PathBuf::from("/e")],
            direction: SplitDirection::SideBySide,
        };
        let tabs = [single("/tmp"), stacked, beside];
        store.save(&tabs);
        assert_eq!(
            fs::read_to_string(dir.join("window")).unwrap(),
            "/tmp\n/a\n-/b\n-/c\n/d\n|/e\n"
        );
        assert_eq!(store.load(), tabs);

        // A pane with no tab above it is a tab of its own.
        fs::write(dir.join("window"), "|/solo\n").unwrap();
        assert_eq!(store.load(), [single("/solo")]);
        let _ = fs::remove_dir_all(&dir);
    }
}
