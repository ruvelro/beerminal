//! The command that usually comes next: after creating a directory, going
//! into it; after staging, committing. Offered at the next prompt, never run
//! on its own.

mod options;
mod words;

use options::Options;
use words::raw_words;

const MKDIR: Options =
    Options { flags: &["-p", "-v", "--parents", "--verbose"], valued: &["-m", "--mode"] };
const GIT_CLONE: Options = Options {
    flags: &[
        "-q",
        "--quiet",
        "-v",
        "--verbose",
        "--progress",
        "-n",
        "--no-checkout",
        "-l",
        "--local",
        "-s",
        "--shared",
        "--recursive",
        "--recurse-submodules",
        "--shallow-submodules",
        "--single-branch",
        "--no-single-branch",
        "--no-tags",
    ],
    valued: &[
        "-b",
        "--branch",
        "-o",
        "--origin",
        "-c",
        "--config",
        "-j",
        "--jobs",
        "--depth",
        "--filter",
        "--reference",
    ],
};
const GIT_INIT: Options =
    Options { flags: &["-q", "--quiet"], valued: &["-b", "--initial-branch"] };
const CARGO_NEW: Options = Options {
    flags: &["-q", "--quiet", "--bin", "--lib"],
    valued: &["--name", "--vcs", "--edition"],
};
const NO_OPTIONS: Options = Options { flags: &[], valued: &[] };

/// Modes of `chmod` that make a file runnable by its owner.
const RUNNABLE_MODES: &[&str] = &["+x", "u+x", "a+x", "ug+x", "700", "744", "750", "755", "775"];

/// What the user will probably type after `line` ended with `exit_code`.
///
/// Only a few plain commands are understood. Names are repeated exactly as
/// they were typed, quotes included, so the shell reads the same name again.
#[must_use]
pub fn follow_up(line: &str, exit_code: i32) -> Option<String> {
    if exit_code != 0 {
        return None;
    }
    let words = raw_words(line)?;
    let words = match words.split_first() {
        Some((&"sudo", rest)) => rest,
        _ => &words[..],
    };
    let (command, arguments) = words.split_first()?;
    match (*command, arguments) {
        ("mkdir", _) => enter(only(&MKDIR, arguments)?),
        ("git", [subcommand, rest @ ..]) => after_git(subcommand, rest),
        ("cargo", ["new" | "init", rest @ ..]) => enter(only(&CARGO_NEW, rest)?),
        ("python" | "python3", ["-m", "venv", rest @ ..]) => {
            Some(format!("source {}/bin/activate", only(&NO_OPTIONS, rest)?))
        }
        ("chmod", [mode, rest @ ..]) if RUNNABLE_MODES.contains(mode) => {
            Some(run(only(&NO_OPTIONS, rest)?))
        }
        _ => None,
    }
}

fn after_git(subcommand: &str, arguments: &[&str]) -> Option<String> {
    match subcommand {
        "clone" => match GIT_CLONE.positionals(arguments)?[..] {
            [repository] => enter(cloned_name(repository)?),
            [_, directory] => enter(directory),
            _ => None,
        },
        "init" => enter(only(&GIT_INIT, arguments)?),
        "add" if !arguments.is_empty() => Some("git commit".to_owned()),
        "commit" if !arguments.iter().any(|word| matches!(*word, "--amend" | "--dry-run")) => {
            Some("git push".to_owned())
        }
        _ => None,
    }
}

/// The single argument of a command with the given options.
fn only<'a>(options: &Options, arguments: &[&'a str]) -> Option<&'a str> {
    match options.positionals(arguments)?[..] {
        [argument] => Some(argument),
        _ => None,
    }
}

#[allow(clippy::unnecessary_wraps)]
fn enter(directory: &str) -> Option<String> {
    Some(format!("cd {directory}"))
}

/// How to run the file just made runnable: by its path, as the shell wants.
fn run(file: &str) -> String {
    let has_path = file.contains('/') || file.starts_with('~');
    if has_path {
        file.to_owned()
    } else {
        format!("./{file}")
    }
}

/// The directory `git clone` makes for `repository`: its last part, without
/// `.git`. `None` unless that is a plain name.
fn cloned_name(repository: &str) -> Option<&str> {
    let trimmed = repository.trim_end_matches('/');
    let trimmed = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    let name = trimmed.rsplit(['/', ':']).next()?;
    let plain = !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'));
    plain.then_some(name)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
