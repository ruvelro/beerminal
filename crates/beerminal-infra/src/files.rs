//! Local file system adapter.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use beerminal_core::ports::{DirEntry, FileSystem};

/// The machine's own file system.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalFileSystem;

impl FileSystem for LocalFileSystem {
    fn exists(&self, path: &Path) -> bool {
        path.symlink_metadata().is_ok()
    }

    fn read(&self, path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
        let file = open_regular(path)?;
        let mut contents = Vec::new();
        file.take(max_bytes.saturating_add(1)).read_to_end(&mut contents).ok()?;
        (contents.len() as u64 <= max_bytes).then_some(contents)
    }

    fn read_tail(&self, path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
        let mut file = open_regular(path)?;
        let length = file.metadata().ok()?.len();
        let skipped = length.saturating_sub(max_bytes);
        file.seek(SeekFrom::Start(skipped)).ok()?;
        let mut contents = Vec::new();
        file.take(max_bytes).read_to_end(&mut contents).ok()?;
        if skipped > 0 {
            // The cut fell inside a line: what is left of it is dropped.
            let line_start = contents.iter().position(|byte| *byte == b'\n').map(|at| at + 1);
            contents.drain(..line_start.unwrap_or(contents.len()));
        }
        Some(contents)
    }

    fn canonicalize(&self, path: &Path) -> Option<PathBuf> {
        std::fs::canonicalize(path).ok()
    }

    fn list_dir(&self, path: &Path, limit: usize) -> Option<Vec<DirEntry>> {
        let entries = std::fs::read_dir(path).ok()?;
        Some(
            entries
                .filter_map(Result::ok)
                .take(limit)
                .map(|entry| DirEntry {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    is_dir: is_dir(&entry),
                })
                .collect(),
        )
    }
}

/// Whether `entry` is a directory or a symbolic link to one, so that a link
/// to a directory can be entered. Only links cost a look at the disk.
fn is_dir(entry: &std::fs::DirEntry) -> bool {
    match entry.file_type() {
        Ok(kind) if kind.is_symlink() => entry.path().is_dir(),
        Ok(kind) => kind.is_dir(),
        Err(_) => false,
    }
}

/// Opens `path` only if it is a regular file. Asked before opening: a named
/// pipe nobody writes to would hold `open` forever.
fn open_regular(path: &Path) -> Option<File> {
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    File::open(path).ok()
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
        let listed: Vec<(&str, bool)> =
            entries.iter().map(|entry| (entry.name.as_str(), entry.is_dir)).collect();
        assert_eq!(listed, [("file.txt", false), ("link", true), ("sub", true)]);
        assert_eq!(fs.list_dir(&dir, 2).unwrap().len(), 2, "the limit is respected");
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
        assert_eq!(fs.read(&std::env::temp_dir(), 100), None, "directories are not files");
        std::fs::remove_file(&path).unwrap();
        assert!(!fs.exists(&path));
        assert_eq!(fs.read(&path, 5), None);
    }

    #[test]
    fn the_tail_starts_at_a_line_and_pipes_are_not_opened() {
        let dir = std::env::temp_dir().join(format!("beerminal-tail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history");
        std::fs::write(&path, b"uno\ndos\ntres\n").unwrap();
        let fs = LocalFileSystem;
        assert_eq!(fs.read_tail(&path, 100).as_deref(), Some(&b"uno\ndos\ntres\n"[..]));
        assert_eq!(fs.read_tail(&path, 7).as_deref(), Some(&b"tres\n"[..]), "no half lines");
        assert_eq!(fs.read_tail(&dir.join("missing"), 7), None);

        let pipe = dir.join("pipe");
        let made = std::process::Command::new("/usr/bin/mkfifo").arg(&pipe).status().unwrap();
        assert!(made.success());
        assert_eq!(fs.read(&pipe, 10), None, "answered without waiting for a writer");
        assert_eq!(fs.read_tail(&pipe, 10), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
