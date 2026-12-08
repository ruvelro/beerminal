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
    let gathered: Vec<Candidate> = sources_for(&request)
        .iter()
        .flat_map(|source| source.candidates(&request.word, env))
        .collect();
    let (candidates, exact_prefix) = select(gathered, &request.word);
    let leading = Leading::of_typed(line.get(request.range.clone()).unwrap_or_default());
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
mod tests {
    use super::*;
    use crate::completion::test_support::FakeFiles;
    use crate::completion::CandidateKind;
    use std::collections::HashSet;
    use std::path::Path;

    fn project() -> FakeFiles {
        FakeFiles::with(&[
            ("/work/src/main.rs", ""),
            ("/work/src/mod.rs", ""),
            ("/work/Mis Docs/nota.txt", ""),
            ("/work/Makefile", "all: build\nbuild:\n\tcc\ntest:\n"),
            ("/work/package.json", r#"{"scripts": {"dev": "vite", "deploy": "x"}}"#),
            ("/work/.env", ""),
            ("/work/.git/HEAD", "ref: refs/heads/main\n"),
            ("/work/.git/config", "[core]\n[remote \"origin\"]\n\turl = x\n[remote \"fork\"]\n"),
            ("/work/.git/refs/heads/main", "abc\n"),
            ("/work/.git/refs/heads/feature/login", "abc\n"),
            ("/work/.git/refs/remotes/origin/main", "abc\n"),
            ("/work/.git/refs/remotes/origin/HEAD", "ref\n"),
            ("/work/.git/packed-refs", "# pack-refs\nabc refs/heads/old\nabc refs/tags/v1.0\n"),
            ("/home/ana/.ssh/config", "Host web\n  HostName 1.2.3.4\nHost *.corp\n"),
            ("/home/ana/.ssh/known_hosts", "github.com ssh-ed25519 AAAA\n"),
            ("/home/ana/notas.txt", ""),
        ])
    }

    /// Completes `line` at its end from `/work` and returns the candidate texts.
    fn texts(line: &str) -> Vec<String> {
        completion(line)
            .map(|c| c.candidates.into_iter().map(|c| c.text).collect())
            .unwrap_or_default()
    }

    fn completion(line: &str) -> Option<Completion> {
        let files = project();
        let commands: HashSet<String> =
            ["git", "grep", "gzip", "ls", "make"].iter().map(|name| (*name).to_owned()).collect();
        let variables = vec!["HOME".to_owned(), "HISTFILE".to_owned(), "PATH".to_owned()];
        let env = Environment {
            cwd: Some("/work"),
            home: Some(Path::new("/home/ana")),
            files: &files,
            commands: &commands,
            variables: &variables,
        };
        complete(line, line.len(), &env)
    }

    #[test]
    fn names_that_look_like_expansions_are_inserted_as_names() {
        let files = FakeFiles::with(&[("/work/~/x", ""), ("/work/$HOME", "")]);
        let (commands, variables) = (HashSet::new(), Vec::new());
        let env = Environment {
            cwd: Some("/work"),
            home: Some(Path::new("/home/ana")),
            files: &files,
            commands: &commands,
            variables: &variables,
        };
        let line = "rm -rf ";
        let completion = complete(line, line.len(), &env).unwrap();
        let mut inserted: Vec<String> = completion
            .candidates
            .iter()
            .map(|candidate| completion.replacement(candidate, true))
            .collect();
        inserted.sort();
        assert_eq!(inserted, [r"\$HOME ", r"\~/"]);
    }

    #[test]
    fn commands_are_completed_in_command_position() {
        assert_eq!(texts("g"), ["git", "grep", "gzip"]);
        assert_eq!(texts("ls | gr"), ["grep"]);
        assert_eq!(texts("which gz"), ["gzip"]);
        assert!(texts("zzz").is_empty());
    }

    #[test]
    fn files_and_directories() {
        assert_eq!(texts("ls "), ["Mis Docs/", "src/", "Makefile", "package.json"]);
        assert_eq!(texts("ls src/m"), ["src/main.rs", "src/mod.rs"]);
        assert_eq!(texts("ls ."), [".git/", ".env"]);
        assert_eq!(texts("cd "), ["Mis Docs/", "src/"], "cd only takes directories");
        assert_eq!(texts("cat ~/no"), ["~/notas.txt"]);
        assert_eq!(texts("ls > Mak"), ["Makefile"]);
        assert_eq!(texts("./sr"), ["./src/"], "a path in command position is a file");
    }

    #[test]
    fn subcommands_options_and_their_arguments() {
        assert_eq!(texts("git ch"), ["checkout", "cherry-pick"]);
        assert_eq!(texts("git --am"), ["--amend"]);
        assert_eq!(texts("git checkout fe"), ["feature/login"]);
        assert_eq!(texts("git --no-pager switch o"), ["old", "origin/main"]);
        assert_eq!(texts("git tag v"), ["v1.0"]);
        assert_eq!(texts("git push "), ["fork", "origin"]);
        assert_eq!(texts("git push origin m"), ["main"]);
        assert_eq!(texts("git add sr"), ["src/"]);
    }

    #[test]
    fn hosts_targets_scripts_and_variables() {
        assert_eq!(texts("ssh "), ["github.com", "web"]);
        assert_eq!(texts("ssh -p 22 w"), ["web"]);
        assert_eq!(texts("make "), ["all", "build", "test"]);
        assert_eq!(texts("npm run d"), ["deploy", "dev"]);
        assert_eq!(texts("echo $H"), ["$HISTFILE", "$HOME"]);
        assert_eq!(texts("scp no"), Vec::<String>::new());
        assert_eq!(texts("scp w"), ["web"]);
    }

    #[test]
    fn replacements_are_escaped_and_closed() {
        let docs = completion("ls Mis").unwrap();
        assert_eq!(docs.range, 3..6);
        assert_eq!(
            docs.replacement(&docs.candidates[0], true),
            r"Mis\ Docs/",
            "no space after a directory"
        );

        let quoted = completion("cat \"Mis Docs/no").unwrap();
        assert_eq!(quoted.replacement(&quoted.candidates[0], true), "\"Mis Docs/nota.txt\" ");

        let command = completion("gz").unwrap();
        assert_eq!(command.replacement(&command.candidates[0], true), "gzip ");
        assert_eq!(command.replacement(&command.candidates[0], false), "gzip");
    }

    #[test]
    fn shared_text_is_offered_only_when_it_adds_something() {
        assert_eq!(completion("ls src/").unwrap().shared_replacement().as_deref(), Some("src/m"));
        assert_eq!(completion("g").unwrap().shared_replacement(), None);
        assert_eq!(
            completion("git chec").unwrap().shared_replacement().as_deref(),
            Some("checkout")
        );
        // A case-insensitive match must not rewrite what was typed.
        assert_eq!(completion("ls make").unwrap().shared_replacement(), None);
    }

    #[test]
    fn candidate_kinds_and_descriptions() {
        let subcommands = completion("git ch").unwrap();
        assert_eq!(subcommands.candidates[0].kind, CandidateKind::Subcommand);
        assert!(subcommands.candidates[0].description.is_some());
        let refs = completion("git checkout ").unwrap();
        assert!(refs.candidates.iter().all(|candidate| candidate.kind == CandidateKind::GitRef));
        assert!(!refs.candidates.iter().any(|candidate| candidate.text.ends_with("HEAD")));
    }
}
