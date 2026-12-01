//! Safe replacement of a file's contents.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use beerminal_core::ports::PatchWriter;

const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;

/// Writes patches atomically, keeping a copy of what was there.
#[derive(Debug, Clone)]
pub struct BackedUpWriter {
    /// Where copies of replaced files are kept.
    backups: PathBuf,
}

impl BackedUpWriter {
    #[must_use]
    pub fn new(backups: PathBuf) -> Self {
        Self { backups }
    }

    fn back_up(&self, path: &Path, contents: &str) -> std::io::Result<()> {
        DirBuilder::new().recursive(true).mode(PRIVATE_DIR).create(&self.backups)?;
        let stamp =
            SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis());
        let name =
            path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        // Two changes within the same millisecond must not share a backup.
        for attempt in 0..100 {
            let target = self.backups.join(format!("{stamp}-{attempt}-{name}"));
            match OpenOptions::new().write(true).create_new(true).mode(PRIVATE_FILE).open(target) {
                Ok(mut file) => return file.write_all(contents.as_bytes()),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(std::io::Error::new(ErrorKind::AlreadyExists, "could not name the backup"))
    }
}

impl PatchWriter for BackedUpWriter {
    fn replace(&self, path: &Path, expected: &str, new: &str) -> Result<(), String> {
        let describe = |error: std::io::Error| error.to_string();
        let current = fs::read_to_string(path).map_err(describe)?;
        if current != expected {
            return Err("the file changed since the change was proposed".to_owned());
        }
        self.back_up(path, &current).map_err(describe)?;

        // Write next to the file and rename over it: readers see the old
        // contents or the new ones, never a half-written file.
        let directory = path.parent().ok_or_else(|| "the file has no directory".to_owned())?;
        let name = path.file_name().ok_or_else(|| "the file has no name".to_owned())?;
        let temporary =
            directory.join(format!(".{}.beerminal-{}", name.to_string_lossy(), std::process::id()));
        let permissions = fs::metadata(path).map_err(describe)?.permissions();
        let written = fs::write(&temporary, new)
            .and_then(|()| fs::set_permissions(&temporary, permissions))
            .and_then(|()| fs::rename(&temporary, path));
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        written.map_err(describe)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn scratch(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("beerminal-patch-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("proyecto")).unwrap();
        dir
    }

    #[test]
    fn the_file_is_replaced_keeping_permissions_and_a_backup() {
        let dir = scratch("replace");
        let file = dir.join("proyecto/run.sh");
        fs::write(&file, "echo viejo\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o750)).unwrap();
        let writer = BackedUpWriter::new(dir.join("copias"));

        writer.replace(&file, "echo viejo\n", "echo nuevo\n").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "echo nuevo\n");
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o750);

        let backups: Vec<_> =
            fs::read_dir(dir.join("copias")).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read_to_string(&backups[0]).unwrap(), "echo viejo\n");
        assert_eq!(fs::metadata(&backups[0]).unwrap().permissions().mode() & 0o777, PRIVATE_FILE);
        let leftovers = fs::read_dir(dir.join("proyecto")).unwrap().count();
        assert_eq!(leftovers, 1, "no temporary file remains");

        // Undoing is the same operation in the other direction, even at once.
        writer.replace(&file, "echo nuevo\n", "echo viejo\n").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "echo viejo\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_changed_meanwhile_is_left_alone() {
        let dir = scratch("stale");
        let file = dir.join("proyecto/a.txt");
        fs::write(&file, "editado por otro\n").unwrap();
        let writer = BackedUpWriter::new(dir.join("copias"));
        assert!(writer.replace(&file, "lo que vio la IA\n", "cambio\n").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "editado por otro\n");
        assert!(!dir.join("copias").exists(), "nothing was backed up either");
        assert!(writer.replace(&dir.join("proyecto/no-existe"), "", "x").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
