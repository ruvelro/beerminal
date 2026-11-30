//! Git branches, tags and remotes, read straight from the repository's files.

use std::path::{Path, PathBuf};

use super::Source;
use crate::completion::{Candidate, CandidateKind, Environment};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_REFS_PER_DIR: usize = 2_000;
/// How far up to look for the repository, and how deep ref names may nest.
const MAX_DEPTH: usize = 24;

/// Branches (local and remote) and tags.
pub(crate) struct GitRefs;

impl Source for GitRefs {
    fn candidates(&self, _word: &str, env: &Environment<'_>) -> Vec<Candidate> {
        let Some(git_dir) = find_git_dir(env) else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for (directory, about) in [
            ("heads", "rama"),
            ("remotes", "rama remota"),
            ("tags", "etiqueta"),
        ] {
            let mut found = Vec::new();
            collect_loose_refs(
                env,
                &git_dir.join("refs").join(directory),
                "",
                0,
                &mut found,
            );
            names.extend(found.into_iter().map(|name| (name, about)));
        }
        names.extend(packed_refs(env, &git_dir));
        names
            .into_iter()
            .filter(|(name, _)| !name.ends_with("/HEAD"))
            .map(|(name, about)| Candidate::described(name, CandidateKind::GitRef, about))
            .collect()
    }
}

/// Configured remotes (`origin`...).
pub(crate) struct GitRemotes;

impl Source for GitRemotes {
    fn candidates(&self, _word: &str, env: &Environment<'_>) -> Vec<Candidate> {
        let Some(git_dir) = find_git_dir(env) else {
            return Vec::new();
        };
        let Some(config) = read_text(env, &git_dir.join("config")) else {
            return Vec::new();
        };
        config
            .lines()
            .filter_map(|line| line.trim().strip_prefix("[remote \"")?.strip_suffix("\"]"))
            .map(|name| Candidate::described(name, CandidateKind::GitRef, "remoto"))
            .collect()
    }
}

/// Finds the `.git` directory of the repository containing the working directory.
fn find_git_dir(env: &Environment<'_>) -> Option<PathBuf> {
    let mut directory = Path::new(env.cwd?);
    for _ in 0..MAX_DEPTH {
        let dot_git = directory.join(".git");
        if env.files.exists(&dot_git.join("HEAD")) {
            return Some(dot_git);
        }
        // In a worktree or submodule `.git` is a file pointing at the real directory.
        if let Some(pointer) = read_text(env, &dot_git) {
            let target = pointer.trim().strip_prefix("gitdir:")?.trim();
            return Some(directory.join(target));
        }
        directory = directory.parent()?;
    }
    None
}

/// Refs stored as one file each; branch names may contain slashes (directories).
fn collect_loose_refs(
    env: &Environment<'_>,
    directory: &Path,
    prefix: &str,
    depth: usize,
    out: &mut Vec<String>,
) {
    if depth > MAX_DEPTH {
        return;
    }
    for entry in env
        .files
        .list_dir(directory, MAX_REFS_PER_DIR)
        .unwrap_or_default()
    {
        let name = format!("{prefix}{}", entry.name);
        if entry.is_dir {
            collect_loose_refs(
                env,
                &directory.join(&entry.name),
                &format!("{name}/"),
                depth + 1,
                out,
            );
        } else {
            out.push(name);
        }
    }
}

/// Refs that git has packed into a single file.
fn packed_refs(env: &Environment<'_>, git_dir: &Path) -> Vec<(String, &'static str)> {
    let Some(packed) = read_text(env, &git_dir.join("packed-refs")) else {
        return Vec::new();
    };
    packed
        .lines()
        .filter_map(|line| line.split_once(' ').map(|(_, name)| name.trim()))
        .filter_map(|name| {
            let (name, about) = None
                .or_else(|| name.strip_prefix("refs/heads/").map(|n| (n, "rama")))
                .or_else(|| {
                    name.strip_prefix("refs/remotes/")
                        .map(|n| (n, "rama remota"))
                })
                .or_else(|| name.strip_prefix("refs/tags/").map(|n| (n, "etiqueta")))?;
            Some((name.to_owned(), about))
        })
        .collect()
}

fn read_text(env: &Environment<'_>, path: &Path) -> Option<String> {
    env.files
        .read(path, MAX_FILE_BYTES)
        .and_then(|bytes| String::from_utf8(bytes).ok())
}
