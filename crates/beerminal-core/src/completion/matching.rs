//! Filtering and ordering of candidates against what was typed.

use super::candidate::Candidate;

const MAX_CANDIDATES: usize = 200;

/// Keeps the candidates that match `typed`, best first.
///
/// Exact-case prefixes win; if there are none, prefixes ignoring case; if
/// there are none either, names that contain the typed letters in order.
/// Returns the survivors and whether they all start with `typed` as written.
pub(super) fn select(mut candidates: Vec<Candidate>, typed: &str) -> (Vec<Candidate>, bool) {
    candidates.sort_by(|a, b| (a.kind, &a.text).cmp(&(b.kind, &b.text)));
    candidates.dedup_by(|a, b| a.text == b.text);

    let lowered = typed.to_lowercase();
    for tier in [Tier::Prefix, Tier::PrefixIgnoringCase, Tier::LettersInOrder] {
        let mut kept: Vec<Candidate> = candidates
            .iter()
            .filter(|candidate| tier.matches(&candidate.text, typed, &lowered))
            .cloned()
            .collect();
        if !kept.is_empty() {
            kept.truncate(MAX_CANDIDATES);
            return (kept, tier == Tier::Prefix);
        }
    }
    (Vec::new(), false)
}

/// Ways of matching, from strictest to loosest.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tier {
    Prefix,
    PrefixIgnoringCase,
    LettersInOrder,
}

impl Tier {
    fn matches(self, text: &str, typed: &str, lowered: &str) -> bool {
        match self {
            Self::Prefix => text.starts_with(typed),
            Self::PrefixIgnoringCase => text.to_lowercase().starts_with(lowered),
            Self::LettersInOrder => is_subsequence(lowered, &text.to_lowercase()),
        }
    }
}

/// The longest text every candidate starts with.
pub(super) fn common_prefix(candidates: &[Candidate]) -> &str {
    let Some((first, rest)) = candidates.split_first() else {
        return "";
    };
    let mut end = first.text.len();
    for candidate in rest {
        end = first
            .text
            .char_indices()
            .zip(candidate.text.chars())
            .take_while(|((index, a), b)| *index < end && a == b)
            .last()
            .map_or(0, |((index, ch), _)| index + ch.len_utf8());
    }
    &first.text[..end]
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut haystack = haystack.chars();
    needle.chars().all(|wanted| haystack.any(|ch| ch == wanted))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::completion::CandidateKind;

    fn files(names: &[&str]) -> Vec<Candidate> {
        names
            .iter()
            .map(|name| Candidate::new(*name, CandidateKind::File))
            .collect()
    }

    fn texts(candidates: &[Candidate]) -> Vec<&str> {
        candidates
            .iter()
            .map(|candidate| candidate.text.as_str())
            .collect()
    }

    #[test]
    fn exact_prefixes_win_and_are_sorted() {
        let (kept, exact) = select(files(&["main.rs", "Makefile", "mod.rs", "lib.rs"]), "m");
        assert_eq!(texts(&kept), ["main.rs", "mod.rs"]);
        assert!(exact);
    }

    #[test]
    fn case_is_ignored_only_when_needed() {
        let (kept, exact) = select(files(&["Makefile", "README.md"]), "make");
        assert_eq!(texts(&kept), ["Makefile"]);
        assert!(!exact);
    }

    #[test]
    fn letters_in_order_are_the_last_resort() {
        let (kept, exact) = select(files(&["docker-compose.yml", "Cargo.toml"]), "dcy");
        assert_eq!(texts(&kept), ["docker-compose.yml"]);
        assert!(!exact);
        assert!(select(files(&["a"]), "zz").0.is_empty());
    }

    #[test]
    fn duplicates_collapse_and_kinds_group() {
        let mut candidates = files(&["b", "a", "a"]);
        candidates.push(Candidate::new("z", CandidateKind::Subcommand));
        let (kept, _) = select(candidates, "");
        assert_eq!(texts(&kept), ["z", "a", "b"]);
    }

    #[test]
    fn common_prefix_respects_character_boundaries() {
        assert_eq!(common_prefix(&files(&["señal", "señor", "seña"])), "señ");
        assert_eq!(common_prefix(&files(&["abc"])), "abc");
        assert_eq!(common_prefix(&files(&["abc", "xyz"])), "");
        assert_eq!(common_prefix(&[]), "");
    }
}
