//! Commands the shell knows: aliases, functions, builtins and programs.

use super::Source;
use crate::completion::{Candidate, CandidateKind, Environment};

pub(crate) struct Commands;

impl Source for Commands {
    fn candidates(&self, _word: &str, env: &Environment<'_>) -> Vec<Candidate> {
        env.commands
            .iter()
            .map(|name| Candidate::new(name, CandidateKind::Command))
            .collect()
    }
}
