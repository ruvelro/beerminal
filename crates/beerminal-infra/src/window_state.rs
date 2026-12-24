//! The open tabs and their panes, kept in a small text file between launches.

use crate::atomic_write::{write_atomically, Access};
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use beerminal_core::ports::{SavedTab, WindowStateStore};
use beerminal_core::screen::{PaneSplit, PaneTree, SplitDirection};

use crate::text_file::{read_text_file, TextFile};

/// Lines read at most: a terminal or a split each.
const MAX_LINES: usize = 60;
/// Starts the line of a split: its direction and the share of its first
/// half follow, and its two halves come in the lines after it.
const SPLIT: char = '[';
const SIDE_BY_SIDE: char = '|';
const STACKED: char = '-';

/// Stores a tab per line, as the directory of its terminal. A tab with
/// panes takes several lines: `[| 500` for a place split side by side
/// whose first half takes 500 thousandths (`[-` if stacked), then each
/// half, which is a directory or another split. Directories whose name has
/// a line break cannot be represented, and are left out with their tab.
#[derive(Debug)]
pub struct FileWindowState {
    path: PathBuf,
    /// What the file holds, as last written by this program: saving the
    /// same tabs again (after every command, say) does not touch the disk.
    written: RefCell<Option<String>>,
}

impl FileWindowState {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path, written: RefCell::new(None) }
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
        let mut lines = content.lines().take(MAX_LINES);
        let mut tabs = Vec::new();
        while let Some(line) = lines.next() {
            // What cannot be understood is skipped: the rest may still be good.
            tabs.extend(read_tree(line, &mut lines, 0));
        }
        tabs
    }

    fn save(&self, tabs: &[SavedTab]) {
        let mut lines = Vec::new();
        for tab in tabs {
            let start = lines.len();
            // A tab is kept whole or not at all: half a tree of panes would
            // come back as loose tabs.
            if !write_tree(tab, &mut lines) || lines.len() > MAX_LINES {
                lines.truncate(start);
            }
        }
        let content = lines.join("\n") + "\n";
        if self.written.borrow().as_deref() == Some(content.as_str()) {
            return;
        }
        // Losing the state only means starting with one tab next time.
        if self.write(&content).is_ok() {
            *self.written.borrow_mut() = Some(content);
        }
    }
}

/// Splits deeper than this are not read: nobody has that many panes.
const MAX_DEPTH: usize = 8;

/// The tree that starts at `line` and goes on in `rest`.
fn read_tree<'a>(
    line: &'a str,
    rest: &mut impl Iterator<Item = &'a str>,
    depth: usize,
) -> Option<SavedTab> {
    let Some(split) = line.strip_prefix(SPLIT) else {
        let directory = Path::new(line);
        return directory.is_absolute().then(|| PaneTree::Leaf(directory.to_path_buf()));
    };
    let direction = match split.chars().next()? {
        SIDE_BY_SIDE => SplitDirection::SideBySide,
        STACKED => SplitDirection::Stacked,
        _ => return None,
    };
    let permille =
        split[1..].trim().parse::<u16>().ok().filter(|share| (1..1000).contains(share))?;
    if depth >= MAX_DEPTH {
        return None;
    }
    let first = read_tree(rest.next()?, rest, depth + 1)?;
    let second = read_tree(rest.next()?, rest, depth + 1)?;
    Some(PaneTree::Split(Box::new(PaneSplit { direction, permille, first, second })))
}

/// Adds the lines of `tree`; `false` if a directory cannot be written.
fn write_tree(tree: &SavedTab, lines: &mut Vec<String>) -> bool {
    match tree {
        PaneTree::Leaf(directory) => match directory.to_str() {
            Some(text) if directory.is_absolute() && !text.contains(['\n', '\r']) => {
                lines.push(text.to_owned());
                true
            }
            _ => false,
        },
        PaneTree::Split(split) => {
            let direction = match split.direction {
                SplitDirection::SideBySide => SIDE_BY_SIDE,
                SplitDirection::Stacked => STACKED,
            };
            lines.push(format!("{SPLIT}{direction} {}", split.permille));
            write_tree(&split.first, lines) && write_tree(&split.second, lines)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beerminal_core::screen::EVEN_SPLIT;

    fn single(directory: &str) -> SavedTab {
        PaneTree::Leaf(PathBuf::from(directory))
    }

    fn scratch(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("beerminal-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn tabs_survive_a_round_trip_and_bad_content_is_ignored() {
        let dir = scratch("state");
        let store = FileWindowState::new(dir.join("sub").join("window"));
        assert!(store.load().is_empty(), "nothing saved yet");

        store.save(&[single("/tmp"), single("/con\nsalto"), single("/Users/x y")]);
        assert_eq!(store.load(), [single("/tmp"), single("/Users/x y")]);

        fs::write(dir.join("sub").join("window"), "relativa\n\n/abs\n").unwrap();
        assert_eq!(store.load(), [single("/abs")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_the_same_tabs_again_does_not_touch_the_file() {
        let dir = scratch("unchanged");
        let store = FileWindowState::new(dir.join("window"));
        store.save(&[single("/tmp")]);
        // Something else wrote it meanwhile: only a real change overwrites it.
        fs::write(dir.join("window"), "/otro\n").unwrap();
        store.save(&[single("/tmp")]);
        assert_eq!(store.load(), [single("/otro")], "nothing was written");
        store.save(&[single("/tmp"), single("/var")]);
        assert_eq!(store.load(), [single("/tmp"), single("/var")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_panes_of_a_tab_are_remembered_as_they_were_split() {
        let dir = scratch("panes");
        let store = FileWindowState::new(dir.join("window"));
        // /a beside (/b over /c), the left one narrower.
        let split = single("/a")
            .with_split(&PathBuf::from("/a"), SplitDirection::SideBySide, 300, PathBuf::from("/b"))
            .with_split(
                &PathBuf::from("/b"),
                SplitDirection::Stacked,
                EVEN_SPLIT,
                PathBuf::from("/c"),
            );
        let tabs = [single("/tmp"), split, single("/z")];
        store.save(&tabs);
        let written = fs::read_to_string(dir.join("window")).unwrap();
        assert_eq!(written, "/tmp\n[| 300\n/a\n[- 500\n/b\n/c\n/z\n");
        assert_eq!(store.load(), tabs);

        // A split cut short or badly written is left out; what follows is read.
        fs::write(dir.join("window"), "[| 300\n/a\n[x 1\n/b\n[- 0\n/c\n").unwrap();
        assert_eq!(store.load(), [single("/b"), single("/c")]);
        let _ = fs::remove_dir_all(&dir);
    }
}
