//! Replacing a file so that nobody ever sees half of it.

use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Readable and writable by the user only.
const PRIVATE: u32 = 0o600;

/// Who may read the file once it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    /// Only the user, whatever the file allowed before.
    Private,
    /// Whoever could read the file being replaced; only the user if it is new.
    AsBefore,
}

/// Writes `content` to `path` through a file next to it that is renamed over
/// it: a reader, or a crash, finds the old content or the new, never a mix.
/// The directory must exist. Nothing is left behind on failure.
pub(crate) fn write_atomically(path: &Path, content: &[u8], access: Access) -> io::Result<()> {
    let invalid = |what: &str| io::Error::new(io::ErrorKind::InvalidInput, what.to_owned());
    // A link (dotfiles kept in a repository, say) stays a link: what it
    // points to is the file that is replaced.
    let resolved = if path.is_symlink() { Some(fs::canonicalize(path)?) } else { None };
    let path = resolved.as_deref().unwrap_or(path);
    let directory = path.parent().ok_or_else(|| invalid("the file has no directory"))?;
    let name = path.file_name().ok_or_else(|| invalid("the file has no name"))?;
    let temporary =
        directory.join(format!(".{}.{}.tmp", name.to_string_lossy(), std::process::id()));
    // One left by a crash of a process with the same id.
    let _ = fs::remove_file(&temporary);

    let written =
        write_aside(&temporary, path, content, access).and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
        return written;
    }
    // The new name is on disk too; a file system that cannot do this still
    // has the file.
    let _ = fs::File::open(directory).and_then(|directory| directory.sync_all());
    written
}

fn write_aside(temporary: &Path, target: &Path, content: &[u8], access: Access) -> io::Result<()> {
    // Created new and private: never written through a link someone left
    // there, and unreadable by others while it is being filled.
    let mut file = OpenOptions::new().write(true).create_new(true).mode(PRIVATE).open(temporary)?;
    file.write_all(content)?;
    let permissions = match (access, fs::metadata(target)) {
        (Access::AsBefore, Ok(metadata)) => metadata.permissions(),
        _ => Permissions::from_mode(PRIVATE),
    };
    file.set_permissions(permissions)?;
    // On disk before it takes the place of the good copy.
    file.sync_all()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("beerminal-atomic-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_file_is_replaced_and_nothing_else_is_left() {
        let dir = temp_dir("replace");
        let file = dir.join("datos.txt");
        write_atomically(&file, b"uno", Access::Private).unwrap();
        write_atomically(&file, b"dos", Access::Private).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "dos");
        assert_eq!(names(&dir), ["datos.txt"]);
        assert_eq!(mode(&file), 0o600);
    }

    #[test]
    fn a_link_stays_a_link_and_its_target_is_replaced() {
        let dir = temp_dir("link");
        fs::create_dir_all(dir.join("dotfiles")).unwrap();
        let real = dir.join("dotfiles/config.toml");
        fs::write(&real, "viejo").unwrap();
        let link = dir.join("config.toml");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_atomically(&link, b"nuevo", Access::AsBefore).unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "nuevo");
        assert_eq!(names(&dir.join("dotfiles")), ["config.toml"]);
    }

    #[test]
    fn permissions_are_kept_only_when_asked() {
        let dir = temp_dir("access");
        let file = dir.join("script.sh");
        fs::write(&file, "viejo").unwrap();
        fs::set_permissions(&file, Permissions::from_mode(0o755)).unwrap();
        write_atomically(&file, b"nuevo", Access::AsBefore).unwrap();
        assert_eq!(mode(&file), 0o755);
        write_atomically(&file, b"privado", Access::Private).unwrap();
        assert_eq!(mode(&file), 0o600);
        write_atomically(&dir.join("recien.txt"), b"x", Access::AsBefore).unwrap();
        assert_eq!(mode(&dir.join("recien.txt")), 0o600, "a new file starts private");
    }

    #[test]
    fn a_failure_leaves_the_old_file_and_no_leftovers() {
        let dir = temp_dir("failure");
        let file = dir.join("datos.txt");
        fs::write(&file, "bueno").unwrap();
        // A directory cannot be renamed over by a file.
        let blocked = dir.join("carpeta");
        fs::create_dir_all(blocked.join("dentro")).unwrap();
        assert!(write_atomically(&blocked, b"x", Access::Private).is_err());
        assert!(write_atomically(&dir.join("no/existe.txt"), b"x", Access::Private).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "bueno");
        assert_eq!(names(&dir), ["carpeta", "datos.txt"]);
    }
}
