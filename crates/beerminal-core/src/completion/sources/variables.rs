//! Shell variables, completed after a `$`.

use super::Source;
use crate::completion::{Candidate, CandidateKind, Environment};

pub(crate) struct Variables;

impl Source for Variables {
    fn candidates(&self, _word: &str, env: &Environment<'_>) -> Vec<Candidate> {
        env.variables
            .iter()
            .map(|name| Candidate::new(format!("${name}"), CandidateKind::Variable))
            .collect()
    }
}
