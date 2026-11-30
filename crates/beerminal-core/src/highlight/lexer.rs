//! Splits a command line into words, operators and comments.

use std::ops::Range;

/// A lexical piece of the line, before it is given a meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Lexeme {
    Word {
        range: Range<usize>,
        unclosed_quote: bool,
    },
    Operator(Range<usize>),
    Comment(Range<usize>),
}

const OPERATOR_CHARS: &[char] = &['|', '&', ';', '<', '>', '(', ')'];

pub(crate) fn lex(text: &str) -> Vec<Lexeme> {
    let mut lexemes = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some(&(start, ch)) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
        } else if ch == '#' {
            lexemes.push(Lexeme::Comment(start..line_end(text, start)));
            while chars.next_if(|(_, ch)| *ch != '\n').is_some() {}
        } else if OPERATOR_CHARS.contains(&ch) {
            let mut end = start + ch.len_utf8();
            chars.next();
            // Doubled operators (`&&`, `||`, `>>`, `<<`, `;;`) are one token.
            if let Some((index, _)) =
                chars.next_if(|(_, next)| *next == ch && ch != '(' && ch != ')')
            {
                end = index + ch.len_utf8();
            }
            lexemes.push(Lexeme::Operator(start..end));
        } else {
            let (end, unclosed_quote) = word_end(text, start);
            while chars.next_if(|(index, _)| *index < end).is_some() {}
            lexemes.push(Lexeme::Word {
                range: start..end,
                unclosed_quote,
            });
        }
    }
    lexemes
}

/// The byte ranges of the words of `text`, respecting quotes.
pub(crate) fn shell_words(text: &str) -> Vec<Range<usize>> {
    lex(text)
        .into_iter()
        .filter_map(|lexeme| match lexeme {
            Lexeme::Word { range, .. } => Some(range),
            _ => None,
        })
        .collect()
}

/// Whether the line cannot be run yet: a quote is open or it ends with a
/// line-continuation backslash.
#[must_use]
pub fn is_incomplete(text: &str) -> bool {
    let open_quote = lex(text).iter().any(|lexeme| {
        matches!(
            lexeme,
            Lexeme::Word {
                unclosed_quote: true,
                ..
            }
        )
    });
    let trailing_backslashes = text.chars().rev().take_while(|ch| *ch == '\\').count();
    open_quote || trailing_backslashes % 2 == 1
}

fn line_end(text: &str, from: usize) -> usize {
    text[from..]
        .find('\n')
        .map_or(text.len(), |offset| from + offset)
}

/// Finds where the word starting at `start` ends, honoring quotes and escapes.
fn word_end(text: &str, start: usize) -> (usize, bool) {
    let mut quote: Option<char> = None;
    let mut chars = text[start..].char_indices();
    while let Some((offset, ch)) = chars.next() {
        match quote {
            Some('\'') if ch == '\'' => quote = None,
            Some('"') if ch == '"' => quote = None,
            Some('"') if ch == '\\' => {
                chars.next();
            }
            Some(_) => {}
            None if ch == '\\' => {
                chars.next();
            }
            None if ch == '\'' || ch == '"' => quote = Some(ch),
            None if ch.is_whitespace() || OPERATOR_CHARS.contains(&ch) => {
                return (start + offset, false);
            }
            None => {}
        }
    }
    (text.len(), quote.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(text: &str) -> Vec<&str> {
        lex(text)
            .into_iter()
            .map(|lexeme| match lexeme {
                Lexeme::Word { range, .. } | Lexeme::Operator(range) | Lexeme::Comment(range) => {
                    &text[range]
                }
            })
            .collect()
    }

    #[test]
    fn words_operators_and_comments_are_separated() {
        assert_eq!(
            pieces("ls -la|grep x && echo ok # fin"),
            ["ls", "-la", "|", "grep", "x", "&&", "echo", "ok", "# fin"]
        );
        assert_eq!(
            pieces("a>>b 2>c; (d)"),
            ["a", ">>", "b", "2", ">", "c", ";", "(", "d", ")"]
        );
    }

    #[test]
    fn quotes_and_escapes_keep_a_word_together() {
        assert_eq!(
            pieces(r#"echo "a b|c" 'd;e' f\ g"#),
            ["echo", r#""a b|c""#, "'d;e'", r"f\ g"]
        );
        assert_eq!(
            pieces(r#"x "con \" dentro" y"#),
            ["x", r#""con \" dentro""#, "y"]
        );
    }

    #[test]
    fn unclosed_quotes_are_detected() {
        let lexemes = lex("echo 'sin cerrar | x");
        assert!(
            matches!(&lexemes[1], Lexeme::Word { unclosed_quote: true, range } if range.end == 20)
        );
        assert!(is_incomplete("echo \"abc"));
        assert!(!is_incomplete("echo \"abc\""));
        assert!(!is_incomplete("echo it\\'s"));
    }

    #[test]
    fn trailing_backslash_continues_the_line() {
        assert!(is_incomplete("ls \\"));
        assert!(!is_incomplete("ls \\\\"));
        assert!(!is_incomplete(""));
    }

    #[test]
    fn multibyte_text_is_handled() {
        assert_eq!(pieces("echo año «ñ» #é"), ["echo", "año", "«ñ»", "#é"]);
    }
}
