//! Where candidates come from. One file per source.

mod commands;
mod files;
mod git;
mod make;
mod npm;
mod options;
mod ssh;
mod variables;

use super::candidate::Candidate;
use super::environment::Environment;

/// Something that can propose completions for a word.
///
/// A source may return more than what matches `word`; filtering and ranking
/// are done once, by the engine. `word` is given so that sources whose
/// candidates depend on it (files inside the directory being typed) can use it.
pub(super) trait Source {
    fn candidates(&self, word: &str, env: &Environment<'_>) -> Vec<Candidate>;
}

pub(super) use commands::Commands;
pub(super) use files::Files;
pub(super) use git::{GitRefs, GitRemotes};
pub(super) use make::MakeTargets;
pub(super) use npm::NpmScripts;
pub(super) use options::{Options, Subcommands};
pub(super) use ssh::Hosts;
pub(super) use variables::Variables;
