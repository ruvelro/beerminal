//! Local file system adapter.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use beerminal_core::ports::{DirEntry, FileSystem};

/// The machine's own file system.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalFileSystem;

impl FileSystem for LocalFileSystem {
    fn exists(&self, path: &Path) -> bool {
        path.symlink_metadata().is_ok()
    }

    fn read(&self, path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
        let file = File::open(path).ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        let mut contents = Vec::new();
        file.take(max_bytes.saturating_add(1))
            .read_to_end(&mut contents)
            .ok()?;
        (contents.len() as u64 <= max_bytes).then_some(contents)
    }

    fn list_dir(&self, path: &Path, limit: usize) -> Option<Vec<DirEntry>> {
        let entries = std::fs::read_dir(path).ok()?;
        Some(
            entries
                .filter_map(Result::ok)
                .take(limit)
                .map(|entry| DirEntry {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    // Follows symbolic links, so a link to a directory can be entered.
                    is_dir: entry.path().is_dir(),
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directories_are_listed_with_their_kind() {
        let dir = std::env::temp_dir().join(format!("beerminal-ls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("file.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(dir.join("sub"), dir.join("link")).unwrap();

        let fs = LocalFileSystem;
        let mut entries = fs.list_dir(&dir, 100).unwrap();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let listed: Vec<(&str, bool)> = entries
            .iter()
            .map(|entry| (entry.name.as_str(), entry.is_dir))
            .collect();
        assert_eq!(listed, [("file.txt", false), ("link", true), ("sub", true)]);
        assert_eq!(
            fs.list_dir(&dir, 2).unwrap().len(),
            2,
            "the limit is respected"
        );
        assert!(fs.list_dir(&dir.join("missing"), 10).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn existence_and_bounded_reads() {
        let path = std::env::temp_dir().join(format!("beerminal-fs-{}", std::process::id()));
        std::fs::write(&path, b"12345").unwrap();
        let fs = LocalFileSystem;
        assert!(fs.exists(&path));
        assert_eq!(fs.read(&path, 5).as_deref(), Some(&b"12345"[..]));
        assert_eq!(fs.read(&path, 4), None, "larger than the limit");
        assert_eq!(
            fs.read(&std::env::temp_dir(), 100),
            None,
            "directories are not files"
        );
        std::fs::remove_file(&path).unwrap();
        assert!(!fs.exists(&path));
        assert_eq!(fs.read(&path, 5), None);
    }
}
