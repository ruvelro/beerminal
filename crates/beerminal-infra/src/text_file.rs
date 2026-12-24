//! Bounded reading of small text files.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;

/// Configuration files are tiny; anything larger is refused rather than loaded.
const MAX_BYTES: u64 = 256 * 1024;

/// What reading a file produced.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TextFile {
    Missing,
    Content(String),
    Unreadable(String),
}

pub(crate) fn read_text_file(path: &Path) -> TextFile {
    // Asked before opening: a named pipe nobody writes to would hold `open`.
    if path.metadata().is_ok_and(|data| !data.is_file()) {
        return TextFile::Unreadable("not a regular file".to_owned());
    }
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return TextFile::Missing,
        Err(error) => return TextFile::Unreadable(error.to_string()),
    };
    let mut content = String::new();
    match file.take(MAX_BYTES + 1).read_to_string(&mut content) {
        Ok(_) if content.len() as u64 > MAX_BYTES => {
            TextFile::Unreadable("the file is too large".to_owned())
        }
        Ok(_) => TextFile::Content(content),
        Err(error) => TextFile::Unreadable(error.to_string()),
    }
}
