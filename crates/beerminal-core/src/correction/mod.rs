//! Fixing typos in a command that just failed, without asking anyone:
//! the closest known command or subcommand, if there is exactly one.

mod distance;

use std::collections::HashSet;

use crate::completion::subcommand_names;

pub use distance::typo_distance;

/// Exit status shells use for "command not found".
pub const COMMAND_NOT_FOUND: i32 = 127;

/// What the user probably meant by the failed `line`, if it can be told.
///
/// With status 127 the command name is corrected against `commands`; with
/// any other failure, the subcommand of a command whose subcommands are known.
#[must_use]
pub fn correct_line(line: &str, exit_code: i32, commands: &HashSet<String>) -> Option<String> {
    if exit_code == 0 {
        return None;
    }
    let (name, rest) = split_word(line.trim_start())?;
    if exit_code == COMMAND_NOT_FOUND && !commands.contains(name) {
        let fixed = closest(name, commands.iter().map(String::as_str))?;
        return Some(format!("{fixed}{rest}"));
    }
    let known = subcommand_names(name)?;
    let (subcommand, tail) = split_word(rest.trim_start())?;
    if subcommand.starts_with('-') || known.contains(&subcommand) {
        return None;
    }
    let fixed = closest(subcommand, known.iter().copied())?;
    Some(format!("{name} {fixed}{tail}"))
}

/// Splits off the first word. `None` for an empty line or a word that is
/// not a plain name (paths, assignments, quoting).
fn split_word(text: &str) -> Option<(&str, &str)> {
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    let (word, rest) = text.split_at(end);
    let plain = !word.is_empty()
        && word.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.' | '+'));
    plain.then_some((word, rest))
}

/// The candidate nearest to `word`, when it is near enough and no other
/// candidate is just as likely. Among equally near ones, the same letters in
/// another order win (the commonest slip), then the same first letter.
fn closest<'a>(word: &str, candidates: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let length = word.chars().count();
    if length < 2 {
        return None;
    }
    let tolerance = if length <= 4 { 1 } else { 2 };
    let mut best: Option<(Likeness, &str)> = None;
    let mut tied = false;
    for candidate in candidates {
        if candidate.chars().count().abs_diff(length) > tolerance {
            continue;
        }
        let distance = typo_distance(word, candidate);
        if distance == 0 || distance > tolerance {
            continue;
        }
        let likeness = (distance, !same_letters(word, candidate), !same_start(word, candidate));
        match best {
            Some((nearest, _)) if likeness > nearest => {}
            Some((nearest, other)) if likeness == nearest => tied |= other != candidate,
            _ => {
                best = Some((likeness, candidate));
                tied = false;
            }
        }
    }
    best.filter(|_| !tied).map(|(_, candidate)| candidate)
}

/// How unlike the word a candidate is; smaller is likelier. The distance
/// comes first, then whether the letters differ, then the first letter.
type Likeness = (usize, bool, bool);

fn same_letters(a: &str, b: &str) -> bool {
    let sorted = |text: &str| {
        let mut chars: Vec<char> = text.chars().collect();
        chars.sort_unstable();
        chars
    };
    sorted(a) == sorted(b)
}

fn same_start(a: &str, b: &str) -> bool {
    a.chars().next() == b.chars().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn an_unknown_command_becomes_the_nearest_known_one() {
        let known = commands(&["git", "grep", "docker", "ls"]);
        assert_eq!(correct_line("gti status", 127, &known).as_deref(), Some("git status"));
        assert_eq!(correct_line("  dokcer ps -a", 127, &known).as_deref(), Some("docker ps -a"));
        assert_eq!(correct_line("sl", 127, &known).as_deref(), Some("ls"));
    }

    #[test]
    fn swapped_letters_beat_other_slips_just_as_near() {
        let known = commands(&["git", "gtf", "ti", "gtk4", "uti"]);
        assert_eq!(correct_line("gti status", 127, &known).as_deref(), Some("git status"));
        let known = commands(&["cat", "bat", "cut"]);
        assert_eq!(correct_line("cta", 127, &known).as_deref(), Some("cat"));
    }

    #[test]
    fn nothing_is_proposed_without_a_clear_winner() {
        let known = commands(&["cat", "cut", "git"]);
        assert_eq!(correct_line("cit a.txt", 127, &known), None, "cat, cut and git are as near");
        assert_eq!(correct_line("zzzzzz", 127, &known), None);
        assert_eq!(correct_line("x", 127, &known), None, "too short to guess");
        assert_eq!(correct_line("./gti", 127, &known), None, "a path is not a name");
        assert_eq!(correct_line("gti status", 0, &known), None, "it did not fail");
        assert_eq!(correct_line("", 127, &known), None);
    }

    #[test]
    fn a_mistyped_subcommand_is_fixed_when_the_command_failed() {
        let known = commands(&["git"]);
        assert_eq!(
            correct_line("git stauts --short", 1, &known).as_deref(),
            Some("git status --short")
        );
        assert_eq!(correct_line("git status", 1, &known), None, "nothing wrong with it");
        assert_eq!(correct_line("git --version", 1, &known), None);
        assert_eq!(correct_line("ls stauts", 1, &known), None, "ls has no subcommands");
    }
}
