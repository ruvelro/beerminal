//! Writing a completed word the way the shell needs to read it.

/// Characters the shell treats specially outside quotes.
const SPECIAL: &[char] = &[
    ' ', '\t', '\n', '!', '"', '#', '$', '&', '\'', '(', ')', '*', ';', '<', '>', '?', '[', '\\',
    ']', '^', '`', '{', '|', '}',
];

/// Returns `text` as it must be typed so the shell reads exactly `text`.
///
/// `quote` is the quote the user opened the word with, if any; the result
/// then starts with that quote and is left open, so the caller can close it.
/// A leading `~` (home directory) and a leading `$` (variable) are kept.
pub(super) fn escape(text: &str, quote: Option<char>) -> String {
    match quote {
        Some('\'') => format!("'{}", text.replace('\'', "'\\''")),
        Some(open) => {
            let mut escaped = String::from(open);
            for ch in text.chars() {
                if matches!(ch, '"' | '\\' | '`') {
                    escaped.push('\\');
                }
                escaped.push(ch);
            }
            escaped
        }
        None => {
            let mut escaped = String::with_capacity(text.len());
            for (index, ch) in text.char_indices() {
                let kept_prefix = index == 0 && matches!(ch, '~' | '$');
                if !kept_prefix && SPECIAL.contains(&ch) {
                    escaped.push('\\');
                }
                escaped.push(ch);
            }
            escaped
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_characters_are_backslashed() {
        assert_eq!(
            escape("mi carpeta/a&b (1).txt", None),
            r"mi\ carpeta/a\&b\ \(1\).txt"
        );
        assert_eq!(escape("normal-file_1.rs", None), "normal-file_1.rs");
    }

    #[test]
    fn home_and_variable_prefixes_survive() {
        assert_eq!(escape("~/Mis Docs", None), r"~/Mis\ Docs");
        assert_eq!(escape("$HOME", None), "$HOME");
        assert_eq!(escape("a$b", None), r"a\$b");
    }

    #[test]
    fn quoted_words_stay_in_their_quotes() {
        assert_eq!(escape("mi carpeta", Some('"')), "\"mi carpeta");
        assert_eq!(escape("di \"hola\"", Some('"')), "\"di \\\"hola\\\"");
        assert_eq!(escape("it's", Some('\'')), "'it'\\''s");
    }
}
