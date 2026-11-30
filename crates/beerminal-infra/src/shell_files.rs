//! Installation of the shell integration scripts.

use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;

/// Makes sure `dir` holds exactly the given `(name, contents)` files.
///
/// The shell executes these files, so the directory is kept private to the
/// user: nobody else may place or alter scripts in it. Files are replaced
/// atomically and only when their contents differ.
pub fn install_files(dir: &Path, files: &[(&str, &str)]) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(dir)?;
    if fs::symlink_metadata(dir)?.file_type().is_symlink() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "integration directory is a symlink",
        ));
    }
    fs::set_permissions(dir, Permissions::from_mode(PRIVATE_DIR))?;

    for (name, contents) in files {
        if !is_plain_file_name(name) {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "invalid integration file name",
            ));
        }
        install_file(dir, name, contents)?;
    }
    Ok(())
}

fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

fn install_file(dir: &Path, name: &str, contents: &str) -> io::Result<()> {
    let target = dir.join(name);
    if fs::read(&target).is_ok_and(|current| current == contents.as_bytes()) {
        return fs::set_permissions(&target, Permissions::from_mode(PRIVATE_FILE));
    }
    let temporary = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let _ = fs::remove_file(&temporary);
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(&temporary)
        .and_then(|mut file| file.write_all(contents.as_bytes()))
        .and_then(|()| fs::rename(&temporary, &target));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("beerminal-install-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn files_are_created_private_and_updated_when_changed() {
        let dir = scratch("create").join("nested").join("zsh");
        install_files(&dir, &[(".zshenv", "one"), ("beerminal.zsh", "two")]).unwrap();
        assert_eq!(fs::read_to_string(dir.join(".zshenv")).unwrap(), "one");
        assert_eq!(mode(&dir), PRIVATE_DIR);
        assert_eq!(mode(&dir.join("beerminal.zsh")), PRIVATE_FILE);

        install_files(&dir, &[(".zshenv", "changed")]).unwrap();
        assert_eq!(fs::read_to_string(dir.join(".zshenv")).unwrap(), "changed");
        let leftovers = fs::read_dir(&dir).unwrap().count();
        assert_eq!(leftovers, 2, "temporary files must not remain");
        let _ = fs::remove_dir_all(scratch("create"));
    }

    #[test]
    fn loose_permissions_are_tightened() {
        let dir = scratch("perms");
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, Permissions::from_mode(0o777)).unwrap();
        fs::write(dir.join("a"), "same").unwrap();
        fs::set_permissions(dir.join("a"), Permissions::from_mode(0o666)).unwrap();

        install_files(&dir, &[("a", "same")]).unwrap();
        assert_eq!(mode(&dir), PRIVATE_DIR);
        assert_eq!(mode(&dir.join("a")), PRIVATE_FILE);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_that_escape_the_directory_are_refused() {
        let dir = scratch("names");
        for name in ["../evil", "a/b", "", ".."] {
            assert!(install_files(&dir, &[(name, "x")]).is_err(), "{name:?}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_symlinked_directory_is_refused() {
        let base = scratch("symlink");
        fs::create_dir_all(base.join("real")).unwrap();
        std::os::unix::fs::symlink(base.join("real"), base.join("link")).unwrap();
        assert!(install_files(&base.join("link"), &[("a", "x")]).is_err());
        let _ = fs::remove_dir_all(&base);
    }
}
