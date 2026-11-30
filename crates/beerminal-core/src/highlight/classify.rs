//! Gives each piece of a command line its meaning.

use super::lexer::{lex, Lexeme};
use super::token::{Token, TokenKind};

/// What the highlighter needs to know about the outside world.
pub trait Lookup {
    /// Whether `name` is a command; `None` if that is not known (yet).
    fn is_command(&self, name: &str) -> Option<bool>;

    /// Whether `path`, as the shell would resolve it, exists.
    fn path_exists(&self, path: &str) -> bool;
}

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
    "if",
    "then",
    "else",
    "elif",
    "while",
    "until",
    "do",
    "!",
    "{",
];

/// Highlights `text`. Tokens are in order and never overlap; text between
/// them (whitespace) is left unstyled.
#[must_use]
pub fn highlight(text: &str, lookup: &dyn Lookup) -> Vec<Token> {
    let mut command_position = true;
    let mut after_redirection = false;
    let mut tokens = Vec::new();

    for lexeme in lex(text) {
        let (range, kind) = match lexeme {
            Lexeme::Comment(range) => (range, TokenKind::Comment),
            Lexeme::Operator(range) => {
                let operator = &text[range.clone()];
                after_redirection = operator.starts_with(['<', '>']);
                // After a pipe or separator a new command starts; a redirection does not change that.
                command_position = command_position || !after_redirection;
                (range, TokenKind::Operator)
            }
            Lexeme::Word {
                range,
                unclosed_quote: true,
            } => (range, TokenKind::Error),
            Lexeme::Word { range, .. } => {
                let word = &text[range.clone()];
                let kind = if after_redirection {
                    argument_kind(word, lookup)
                } else if command_position {
                    command_position = is_assignment(word) || COMMAND_PREFIXES.contains(&word);
                    command_kind(word, lookup)
                } else {
                    argument_kind(word, lookup)
                };
                after_redirection = false;
                (range, kind)
            }
        };
        tokens.push(Token { range, kind });
    }
    tokens
}

fn command_kind(word: &str, lookup: &dyn Lookup) -> TokenKind {
    if is_assignment(word) {
        return TokenKind::Variable;
    }
    if let Some(kind) = quoted_or_variable(word) {
        return kind;
    }
    let known = if looks_like_path(word) {
        Some(lookup.path_exists(word))
    } else {
        lookup.is_command(word)
    };
    match known {
        Some(true) => TokenKind::Command,
        Some(false) => TokenKind::UnknownCommand,
        None => TokenKind::Text,
    }
}

fn argument_kind(word: &str, lookup: &dyn Lookup) -> TokenKind {
    if let Some(kind) = quoted_or_variable(word) {
        return kind;
    }
    if word.starts_with('-') && word.len() > 1 {
        TokenKind::Option
    } else if lookup.path_exists(word) {
        TokenKind::Path
    } else {
        TokenKind::Text
    }
}

fn quoted_or_variable(word: &str) -> Option<TokenKind> {
    match word.chars().next()? {
        '\'' | '"' => Some(TokenKind::String),
        '$' if word.len() > 1 => Some(TokenKind::Variable),
        _ => None,
    }
}

/// `NAME=value` at the start of a command.
fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn looks_like_path(word: &str) -> bool {
    word.contains('/') || word.starts_with('~')
}

#[cfg(test)]
mod tests {
    use super::*;
    use TokenKind::{Command, Comment, Error, Operator, Path, Text, UnknownCommand, Variable};

    struct Fake;

    impl Lookup for Fake {
        fn is_command(&self, name: &str) -> Option<bool> {
            match name {
                "pending" => None,
                other => Some(
                    ["ls", "git", "grep", "echo", "sudo", "if", "then", "cat"].contains(&other),
                ),
            }
        }

        fn path_exists(&self, path: &str) -> bool {
            ["src", "./run.sh", "/etc/hosts", "~/notas.txt"].contains(&path)
        }
    }

    fn kinds(text: &str) -> Vec<(&str, TokenKind)> {
        highlight(text, &Fake)
            .into_iter()
            .map(|token| (&text[token.range], token.kind))
            .collect()
    }

    #[test]
    fn commands_options_and_paths() {
        assert_eq!(
            kinds("ls -la src nada"),
            [
                ("ls", Command),
                ("-la", TokenKind::Option),
                ("src", Path),
                ("nada", Text),
            ]
        );
    }

    #[test]
    fn unknown_and_pending_commands() {
        assert_eq!(kinds("gti status")[0], ("gti", UnknownCommand));
        assert_eq!(kinds("pending x")[0], ("pending", Text));
        assert_eq!(kinds("./run.sh")[0], ("./run.sh", Command));
        assert_eq!(kinds("./missing.sh")[0], ("./missing.sh", UnknownCommand));
    }

    #[test]
    fn every_pipeline_stage_starts_with_a_command() {
        assert_eq!(
            kinds("cat /etc/hosts | grep x && echo ok; nope"),
            [
                ("cat", Command),
                ("/etc/hosts", Path),
                ("|", Operator),
                ("grep", Command),
                ("x", Text),
                ("&&", Operator),
                ("echo", Command),
                ("ok", Text),
                (";", Operator),
                ("nope", UnknownCommand),
            ]
        );
    }

    #[test]
    fn prefixes_assignments_and_redirections() {
        assert_eq!(
            kinds("FOO=1 sudo ls > src"),
            [
                ("FOO=1", Variable),
                ("sudo", Command),
                ("ls", Command),
                (">", Operator),
                ("src", Path),
            ]
        );
        assert_eq!(kinds("if ls; then echo x")[3].1, Command);
        assert_eq!(kinds("> /etc/hosts echo")[2], ("echo", Command));
    }

    #[test]
    fn strings_variables_comments_and_errors() {
        assert_eq!(
            kinds("echo \"hola\" $HOME '~' # nota"),
            [
                ("echo", Command),
                ("\"hola\"", TokenKind::String),
                ("$HOME", Variable),
                ("'~'", TokenKind::String),
                ("# nota", Comment),
            ]
        );
        assert_eq!(kinds("echo 'abierta")[1], ("'abierta", Error));
        assert_eq!(kinds("echo $")[1], ("$", Text));
    }

    #[test]
    fn tokens_are_ordered_and_disjoint() {
        let text = "FOO=1 git log --oneline | grep 'a b' > ~/notas.txt # fin";
        let tokens = highlight(text, &Fake);
        assert!(tokens
            .windows(2)
            .all(|pair| pair[0].range.end <= pair[1].range.start));
        assert!(tokens.iter().all(|token| token.range.end <= text.len()));
    }
}
