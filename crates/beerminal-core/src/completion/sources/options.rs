//! Subcommands and options of well-known commands.

use super::Source;
use crate::completion::signatures::Spec;
use crate::completion::{Candidate, CandidateKind, Environment};

pub(crate) struct Subcommands(pub &'static Spec);

impl Source for Subcommands {
    fn candidates(&self, _word: &str, _env: &Environment<'_>) -> Vec<Candidate> {
        self.0
            .subcommands
            .iter()
            .map(|sub| Candidate::described(sub.name, CandidateKind::Subcommand, sub.about))
            .collect()
    }
}

pub(crate) struct Options(pub &'static Spec);

impl Source for Options {
    fn candidates(&self, _word: &str, _env: &Environment<'_>) -> Vec<Candidate> {
        self.0
            .options
            .iter()
            .map(|(name, about)| Candidate::described(*name, CandidateKind::Option, about))
            .collect()
    }
}
