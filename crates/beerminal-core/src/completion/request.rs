//! Works out what is being completed from the line and the cursor.

use std::ops::Range;

use crate::highlight::{lex, Lexeme};

/// Words after which the next word is still a command.
const COMMAND_PREFIXES: &[&str] = &[
    "sudo",
    "command",
    "builtin",
    "exec",
    "nohup",
    "time",
    "env",
    "noglob",
    "nocorrect",
];

/// Where the word being completed sits in its command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordPosition {
    /// The command itself.
    Command,
    /// An argument of `command`; `previous` are the words between them.
    Argument {
        command: String,
        previous: Vec<String>,
    },
    /// The target of a redirection (`>`, `<`).
    Redirection,
}

/// What to complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The part of the word before the cursor, without quotes or escapes.
    pub word: String,
    /// The bytes of the line that a completion replaces.
    pub range: Range<usize>,
    /// The quote the word was opened with, if any.
    pub quote: Option<char>,
    pub position: WordPosition,
}

impl Request {
    /// Analyses `line` up to the byte offset `cursor`. Returns `None` where
    /// nothing can be completed (inside a comment).
    #[must_use]
    pub fn parse(line: &str, cursor: usize) -> Option<Self> {
        let before = line.get(..cursor)?;
        let mut lexemes = lex(before);
        if matches!(lexemes.last(), Some(Lexeme::Comment(_))) {
            return None;
        }
        // A word that touches the cursor is the one being completed;
        // otherwise a new, empty word starts at the cursor.
        let partial = match lexemes.last() {
            Some(Lexeme::Word { range, .. }) if range.end == cursor => {
                let range = range.clone();
                lexemes.pop();
                range
            }
            _ => cursor..cursor,
        };
        let raw = &before[partial.clone()];
        let quote = raw.chars().next().filter(|ch| matches!(ch, '"' | '\''));
        Some(Self {
            word: unquote(raw),
            range: partial,
            quote,
            position: position(before, &lexemes),
        })
    }
}

/// Decides the position from the lexemes that precede the word.
fn position(text: &str, preceding: &[Lexeme]) -> WordPosition {
    // Only the current simple command matters: start after the last separator.
    let start = preceding
        .iter()
        .rposition(|lexeme| matches!(lexeme, Lexeme::Operator(range) if !is_redirection(&text[range.clone()])))
        .map_or(0, |index| index + 1);
    let segment = &preceding[start..];
    if let Some(Lexeme::Operator(_)) = segment.last() {
        return WordPosition::Redirection;
    }

    let mut words = Vec::new();
    let mut skip_next = false;
    for lexeme in segment {
        match lexeme {
            // A redirection and its target are not arguments.
            Lexeme::Operator(_) => skip_next = true,
            Lexeme::Word { .. } if skip_next => skip_next = false,
            Lexeme::Word { range, .. } => words.push(unquote(&text[range.clone()])),
            Lexeme::Comment(_) => {}
        }
    }
    let mut words = words
        .into_iter()
        .skip_while(|word| COMMAND_PREFIXES.contains(&word.as_str()) || is_assignment(word));
    match words.next() {
        None => WordPosition::Command,
        Some(command) => WordPosition::Argument {
            command,
            previous: words.collect(),
        },
    }
}

fn is_redirection(operator: &str) -> bool {
    operator.starts_with(['<', '>'])
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    })
}

/// Removes quotes and backslash escapes, giving the text the shell would see.
fn unquote(raw: &str) -> String {
    let mut plain = String::with_capacity(raw.len());
    let mut quote: Option<char> = None;
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (Some(open), _) if ch == open => quote = None,
            (Some('\''), _) => plain.push(ch),
            (None, '\'' | '"') => quote = Some(ch),
            (_, '\\') => plain.extend(chars.next()),
            _ => plain.push(ch),
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Request {
        Request::parse(line, line.len()).unwrap()
    }

    fn argument(command: &str, previous: &[&str]) -> WordPosition {
        WordPosition::Argument {
            command: command.to_owned(),
            previous: previous.iter().map(|word| (*word).to_owned()).collect(),
        }
    }

    #[test]
    fn first_word_is_a_command() {
        let request = parse("gi");
        assert_eq!(
            (request.word.as_str(), request.range, request.position),
            ("gi", 0..2, WordPosition::Command)
        );
        assert_eq!(parse("").position, WordPosition::Command);
        assert_eq!(parse("sudo FOO=1 gi").position, WordPosition::Command);
    }

    #[test]
    fn later_words_are_arguments_with_their_history() {
        let request = parse("git checkout ma");
        assert_eq!(request.word, "ma");
        assert_eq!(request.range, 13..15);
        assert_eq!(request.position, argument("git", &["checkout"]));
        assert_eq!(parse("git ").position, argument("git", &[]));
        assert_eq!(parse("git ").range, 4..4);
    }

    #[test]
    fn each_pipeline_stage_is_its_own_command() {
        assert_eq!(parse("cat x | gre").position, WordPosition::Command);
        assert_eq!(parse("make && git pu").position, argument("git", &[]));
        assert_eq!(parse("(cd sr").position, argument("cd", &[]));
    }

    #[test]
    fn redirections_are_not_arguments() {
        assert_eq!(parse("ls > ou").position, WordPosition::Redirection);
        assert_eq!(parse("ls > out -l").position, argument("ls", &[]));
    }

    #[test]
    fn quotes_and_escapes_are_removed_from_the_word() {
        let escaped = parse(r"cat mi\ carp");
        assert_eq!((escaped.word.as_str(), escaped.quote), ("mi carp", None));
        let quoted = parse("cat \"mi carp");
        assert_eq!(
            (quoted.word.as_str(), quoted.quote, quoted.range),
            ("mi carp", Some('"'), 4..12)
        );
        assert_eq!(parse("cat 'a\\b").word, "a\\b");
    }

    #[test]
    fn only_the_text_before_the_cursor_counts() {
        let request = Request::parse("git chec main", 8).unwrap();
        assert_eq!((request.word.as_str(), request.range), ("chec", 4..8));
        assert_eq!(
            Request::parse("git checkout", 3).unwrap().position,
            WordPosition::Command
        );
    }

    #[test]
    fn nothing_is_completed_inside_a_comment() {
        assert_eq!(Request::parse("ls # com", 8), None);
        assert_eq!(Request::parse("ls", 9), None, "cursor out of range");
    }
}
