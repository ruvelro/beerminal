//! Targets of the Makefile in the working directory.

use std::path::Path;

use super::Source;
use crate::completion::{Candidate, CandidateKind, Environment};

const MAKEFILES: [&str; 3] = ["GNUmakefile", "makefile", "Makefile"];
const MAX_FILE_BYTES: u64 = 1024 * 1024;

pub(crate) struct MakeTargets;

impl Source for MakeTargets {
    fn candidates(&self, _word: &str, env: &Environment<'_>) -> Vec<Candidate> {
        let Some(cwd) = env.cwd else {
            return Vec::new();
        };
        MAKEFILES
            .iter()
            .find_map(|name| env.files.read(&Path::new(cwd).join(name), MAX_FILE_BYTES))
            .map(|bytes| targets(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default()
            .into_iter()
            .map(|target| Candidate::new(target, CandidateKind::Target))
            .collect()
    }
}

/// Names before the colon of rule lines, without special or pattern targets.
fn targets(makefile: &str) -> Vec<String> {
    makefile
        .lines()
        .filter(|line| !line.starts_with(['\t', ' ', '#', '.']))
        .filter_map(|line| {
            let (names, rest) = line.split_once(':')?;
            // `VAR := value` and `VAR ::= value` are assignments, not rules.
            (!rest.starts_with('=') && !rest.starts_with(":=") && !names.contains('='))
                .then_some(names)
        })
        .flat_map(str::split_whitespace)
        .filter(|name| !name.contains(['%', '$', '(']))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_targets_and_assignments_are_not() {
        let makefile = "CC := gcc\nOUT = build\n.PHONY: all\nall: build test\n\tcc x\n\
                        build test-unit:\n%.o: %.c\n# clean: no\n$(OUT)/x: y\nurl::= a\n";
        assert_eq!(targets(makefile), ["all", "build", "test-unit"]);
    }
}
