//! The completion offered inline while typing: the most likely way to
//! finish the argument under the cursor, shown dimmed after it.

use super::candidate::{Candidate, CandidateKind};
use super::engine::complete;
use super::environment::Environment;
use super::request::{Request, WordPosition};

/// How many recent commands are looked at to tell which candidate is likelier.
const HISTORY_LOOKBACK: usize = 300;

/// What to show after the cursor at the end of `line`: the rest of the
/// best candidate for the argument being typed. `history` lists past
/// commands, newest first; candidates used in them are preferred, then
/// directories. Before any letter of a name is typed, only something used
/// before is offered.
#[must_use]
pub fn inline_suggestion<'h>(
    line: &str,
    env: &Environment<'_>,
    history: impl Iterator<Item = &'h str>,
) -> Option<String> {
    let request = Request::parse(line, line.len())?;
    if request.position == WordPosition::Command {
        return None;
    }
    let completion = complete(line, line.len(), env).filter(|found| found.matches_prefix())?;
    let history: Vec<&str> = history.take(HISTORY_LOOKBACK).collect();

    let mut best: Option<(&Candidate, (usize, bool))> = None;
    for candidate in &completion.candidates {
        let rank = (uses(candidate, &history), candidate.kind == CandidateKind::Directory);
        // Ties keep the first one, which is the engine's own order.
        if best.is_none_or(|(_, top)| rank > top) {
            best = Some((candidate, rank));
        }
    }
    let (candidate, (used, _)) = best?;
    // With no letters of the name typed yet, the first entry of a directory
    // would be a guess: offer only something used before.
    let nothing_typed = request.word.is_empty() || request.word.ends_with('/');
    if nothing_typed && used == 0 {
        return None;
    }
    let typed = line.get(completion.range.clone())?;
    let whole = completion.replacement(candidate, false);
    whole.strip_prefix(typed).filter(|rest| !rest.is_empty()).map(str::to_owned)
}

/// In how many past commands `candidate` appears.
fn uses(candidate: &Candidate, history: &[&str]) -> usize {
    // Past commands may have reached it by another path: compare the name.
    let trimmed = candidate.text.trim_end_matches('/');
    let name = trimmed.rsplit('/').next().unwrap_or(trimmed);
    if name.is_empty() {
        return 0;
    }
    history.iter().filter(|command| command.contains(name)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::completion::test_support::FakeFiles;
    use std::collections::HashSet;

    fn suggest(line: &str, history: &[&str]) -> Option<String> {
        // Directories exist as the ancestors of the files in them.
        let files = FakeFiles::with(&[
            ("/home/root/.profile", ""),
            ("/home/ruvelro/datos/a.csv", ""),
            ("/home/ruvelro/docker/compose.yml", ""),
            ("/home/ruvelro/mi carpeta/x", ""),
            ("/home/ruvelro/notas.txt", ""),
        ]);
        let commands = HashSet::new();
        let env = Environment {
            cwd: Some("/home/ruvelro"),
            home: None,
            files: &files,
            commands: &commands,
            variables: &[],
        };
        inline_suggestion(line, &env, history.iter().copied())
    }

    #[test]
    fn the_rest_of_the_most_likely_path_is_offered() {
        assert_eq!(suggest("cd /home/ru", &[]).as_deref(), Some("velro/"));
        assert_eq!(suggest("cd d", &[]).as_deref(), Some("atos/"), "first in order");
        assert_eq!(
            suggest("cd d", &["ls", "cd docker && ls"]).as_deref(),
            Some("ocker/"),
            "what was used before wins"
        );
        assert_eq!(suggest("cat n", &[]).as_deref(), Some("otas.txt"));
        assert_eq!(suggest("cd mi", &[]).as_deref(), Some("\\ carpeta/"), "escaped as typed");
    }

    #[test]
    fn nothing_is_offered_without_grounds() {
        assert_eq!(suggest("cd zz", &[]), None);
        assert_eq!(suggest("c", &[]), None, "command names are left to the history");
        assert_eq!(suggest("cd ", &[]), None, "nothing typed and nothing known");
        assert_eq!(suggest("cd ", &["cd datos"]).as_deref(), Some("datos/"));
        assert_eq!(suggest("cd /home/ruvelro/", &[]), None);
        assert_eq!(
            suggest("cd /home/ruvelro/", &["cd docker"]).as_deref(),
            Some("docker/"),
            "known by its name, whatever path led to it"
        );
    }
}
