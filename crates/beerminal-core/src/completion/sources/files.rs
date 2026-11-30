//! Files and directories.

use std::path::{Path, PathBuf};

use super::Source;
use crate::completion::{Candidate, CandidateKind, Environment};
use crate::highlight::resolve_shell_path;

/// Directories with more entries than this are not listed completely.
const MAX_ENTRIES: usize = 5_000;

pub(crate) struct Files {
    pub directories_only: bool,
}

impl Source for Files {
    fn candidates(&self, word: &str, env: &Environment<'_>) -> Vec<Candidate> {
        // "src/ma" lists `src` and offers "src/main.rs"; "ma" lists the current directory.
        let (typed_dir, name_prefix) = word
            .rfind('/')
            .map_or(("", word), |slash| word.split_at(slash + 1));
        let Some(directory) = directory_to_list(typed_dir, env) else {
            return Vec::new();
        };
        let Some(entries) = env.files.list_dir(&directory, MAX_ENTRIES) else {
            return Vec::new();
        };
        // Hidden files are offered only when the user starts typing a dot.
        let show_hidden = name_prefix.starts_with('.');
        entries
            .into_iter()
            .filter(|entry| show_hidden || !entry.name.starts_with('.'))
            .filter(|entry| entry.is_dir || !self.directories_only)
            .map(|entry| {
                if entry.is_dir {
                    Candidate::new(
                        format!("{typed_dir}{}/", entry.name),
                        CandidateKind::Directory,
                    )
                } else {
                    Candidate::new(format!("{typed_dir}{}", entry.name), CandidateKind::File)
                }
            })
            .collect()
    }
}

fn directory_to_list(typed_dir: &str, env: &Environment<'_>) -> Option<PathBuf> {
    if typed_dir.is_empty() {
        return env.cwd.map(|cwd| Path::new(cwd).to_path_buf());
    }
    resolve_shell_path(typed_dir, env.cwd, env.home)
}
