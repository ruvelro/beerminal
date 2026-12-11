//! Chooses the sources for a word and turns their answers into a completion.

use std::ops::Range;

use super::candidate::Candidate;
use super::environment::Environment;
use super::escape::{escape, Leading};
use super::matching::{common_prefix, select};
use super::request::{Request, WordPosition};
use super::signatures::{spec_for, ArgKind, Spec};
use super::sources::{
    Commands, Files, GitRefs, GitRemotes, Hosts, MakeTargets, NpmScripts, Options, Source,
    Subcommands, Variables,
};

/// The ways the word under the cursor can be completed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// The bytes of the line that a candidate replaces.
    pub range: Range<usize>,
    /// Candidates, best first. Never empty.
    pub candidates: Vec<Candidate>,
    quote: Option<char>,
    /// Whether the typed word starts with a `~` or `$` meant to expand.
    leading: Leading,
    word: String,
    /// Every candidate starts with the typed word exactly.
    exact_prefix: bool,
}

/// Completes `line` at the byte offset `cursor`. `None` means there is
/// nothing to offer.
#[must_use]
pub fn complete(line: &str, cursor: usize, env: &Environment<'_>) -> Option<Completion> {
    let request = Request::parse(line, cursor)?;
    let leading = Leading::of_typed(line.get(request.range.clone()).unwrap_or_default());
    // An escaped "~" names a file called that, not the home directory: it
    // is looked up as "./~", which no source takes for anything else.
    let literal_tilde = leading == Leading::Literal && request.word.starts_with('~');
    let looked_up =
        if literal_tilde { format!("./{}", request.word) } else { request.word.clone() };
    let gathered: Vec<Candidate> = sources_for(&request)
        .iter()
        .flat_map(|source| source.candidates(&looked_up, env))
        .filter_map(|candidate| match candidate.text.strip_prefix("./") {
            Some(text) if literal_tilde => Some(Candidate { text: text.to_owned(), ..candidate }),
            _ if literal_tilde => None,
            _ => Some(candidate),
        })
        .collect();
    let (candidates, exact_prefix) = select(gathered, &request.word);
    (!candidates.is_empty()).then_some(Completion {
        range: request.range,
        candidates,
        quote: request.quote,
        leading,
        word: request.word,
        exact_prefix,
    })
}

impl Completion {
    /// Whether every candidate starts with what was typed, so that it can
    /// be shown as a continuation of it.
    #[must_use]
    pub fn matches_prefix(&self) -> bool {
        self.exact_prefix
    }

    /// The text to put in place of the word for `candidate`. When `finished`,
    /// the word is closed: its quote, and a space unless more is expected.
    #[must_use]
    pub fn replacement(&self, candidate: &Candidate, finished: bool) -> String {
        let mut text = escape(&candidate.text, self.quote, self.leading);
        if finished && !candidate.continues() {
            text.extend(self.quote);
            text.push(' ');
        }
        text
    }

    /// What all candidates have in common beyond what was typed, as text to
    /// put in place of the word. `None` if there is nothing to add.
    #[must_use]
    pub fn shared_replacement(&self) -> Option<String> {
        let shared = common_prefix(&self.candidates);
        (self.exact_prefix && shared.len() > self.word.len())
            .then(|| escape(shared, self.quote, self.leading))
    }
}

/// The sources that apply to the word being completed.
fn sources_for(request: &Request) -> Vec<Box<dyn Source>> {
    let word = request.word.as_str();
    if word.starts_with('$') {
        return vec![Box::new(Variables)];
    }
    match &request.position {
        WordPosition::Redirection => vec![files()],
        // A command written with a path is a file, not a name to look up.
        WordPosition::Command if word.contains('/') || word.starts_with(['~', '.']) => {
            vec![files()]
        }
        WordPosition::Command => vec![Box::new(Commands)],
        WordPosition::Argument { command, previous } => match spec_for(command) {
            Some(spec) => sources_for_argument(spec, previous, word),
            None => vec![files()],
        },
    }
}

fn sources_for_argument(
    spec: &'static Spec,
    previous: &[String],
    word: &str,
) -> Vec<Box<dyn Source>> {
    if word.starts_with('-') {
        return vec![Box::new(Options(spec))];
    }
    // Options do not count as positional arguments.
    let positional: Vec<&str> =
        previous.iter().map(String::as_str).filter(|arg| !arg.starts_with('-')).collect();
    if spec.subcommands.is_empty() {
        return sources_for_kind(spec.args, positional.len());
    }
    match positional.split_first() {
        None => vec![Box::new(Subcommands(spec))],
        Some((name, rest)) => {
            let kind = spec
                .subcommands
                .iter()
                .find(|sub| sub.name == *name)
                .map_or(spec.args, |sub| sub.args);
            sources_for_kind(kind, rest.len())
        }
    }
}

/// `index` is the position of the argument among the positional ones.
fn sources_for_kind(kind: ArgKind, index: usize) -> Vec<Box<dyn Source>> {
    match kind {
        ArgKind::Files => vec![files()],
        ArgKind::Directories => vec![Box::new(Files { directories_only: true })],
        ArgKind::GitRefs => vec![Box::new(GitRefs)],
        ArgKind::GitRemoteThenRefs if index == 0 => vec![Box::new(GitRemotes)],
        ArgKind::GitRemoteThenRefs => vec![Box::new(GitRefs)],
        ArgKind::Hosts => vec![Box::new(Hosts)],
        ArgKind::HostsAndFiles => vec![Box::new(Hosts), files()],
        ArgKind::MakeTargets => vec![Box::new(MakeTargets)],
        ArgKind::NpmScripts => vec![Box::new(NpmScripts)],
        ArgKind::Commands => vec![Box::new(Commands)],
    }
}

fn files() -> Box<dyn Source> {
    Box::new(Files { directories_only: false })
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
