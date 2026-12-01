//! The open tabs, kept in a small text file between launches.

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use beerminal_core::ports::WindowStateStore;

use crate::text_file::{read_text_file, TextFile};

const MAX_TABS: usize = 20;

/// Stores one directory per line. Directories whose name has a line break
/// cannot be represented and are left out.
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
        // Written aside and renamed, so a crash never leaves half a file.
        let scratch = self.path.with_extension("tmp");
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&scratch)?;
        file.write_all(content.as_bytes())?;
        fs::rename(&scratch, &self.path)
    }
}

impl WindowStateStore for FileWindowState {
    fn load(&self) -> Vec<PathBuf> {
        let TextFile::Content(content) = read_text_file(&self.path) else {
            return Vec::new();
        };
        content
            .lines()
            .map(Path::new)
            .filter(|path| path.is_absolute())
            .take(MAX_TABS)
            .map(Path::to_path_buf)
            .collect()
    }

    fn save(&self, tabs: &[PathBuf]) {
        let lines: Vec<&str> = tabs
            .iter()
            .filter_map(|tab| tab.to_str())
            .filter(|tab| !tab.contains(['\n', '\r']))
            .take(MAX_TABS)
            .collect();
        // Losing the state only means starting with one tab next time.
        let _ = self.write(&(lines.join("\n") + "\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_survive_a_round_trip_and_bad_content_is_ignored() {
        let dir = std::env::temp_dir().join(format!("beerminal-state-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = FileWindowState::new(dir.join("sub").join("window"));
        assert!(store.load().is_empty(), "nothing saved yet");

        let tabs =
            [PathBuf::from("/tmp"), PathBuf::from("/con\nsalto"), PathBuf::from("/Users/x y")];
        store.save(&tabs);
        assert_eq!(store.load(), [PathBuf::from("/tmp"), PathBuf::from("/Users/x y")]);

        fs::write(dir.join("sub").join("window"), "relativa\n\n/abs\n").unwrap();
        assert_eq!(store.load(), [PathBuf::from("/abs")]);
        let _ = fs::remove_dir_all(&dir);
    }
}
