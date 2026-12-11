//! Writing a completed word the way the shell needs to read it.

/// Characters the shell treats specially outside quotes.
const SPECIAL: &[char] = &[
    ' ', '\t', '\n', '!', '"', '#', '$', '&', '\'', '(', ')', '*', ';', '<', '>', '?', '[', '\\',
    ']', '^', '`', '{', '|', '}',
];

/// What a `~` or `$` at the start of a completed word means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Leading {
    /// The user typed it: it stands for the home directory or a variable.
    Expansion,
    /// It is part of a name (a file called `~` or `$HOME`) and must reach
    /// the shell as that character.
    Literal,
}

impl Leading {
    /// How the word the user typed (`raw`, as written on the line) starts.
    pub(super) fn of_typed(raw: &str) -> Self {
        let unquoted = raw.strip_prefix('"').unwrap_or(raw);
        if unquoted.starts_with(['~', '$']) {
            Self::Expansion
        } else {
            Self::Literal
        }
    }
}

/// Returns `text` as it must be typed so the shell reads exactly `text`.
///
/// `quote` is the quote the user opened the word with, if any; the result
/// then starts with that quote and is left open, so the caller can close it.
/// A leading `~` (home directory) or `$` (variable) is kept only when the
/// user typed it; one that comes from a file name is escaped, so that
/// completing a directory called `~` never produces the home directory.
pub(super) fn escape(text: &str, quote: Option<char>, leading: Leading) -> String {
    let expands = |index: usize, ch: char| {
        index == 0 && leading == Leading::Expansion && matches!(ch, '~' | '$')
    };
    match quote {
        Some('\'') => format!("'{}", text.replace('\'', "'\\''")),
        Some(open) => {
            let mut escaped = String::from(open);
            for (index, ch) in text.char_indices() {
                if matches!(ch, '"' | '\\' | '`') || (ch == '$' && !expands(index, ch)) {
                    escaped.push('\\');
                }
                escaped.push(ch);
            }
            escaped
        }
        None => {
            let mut escaped = String::with_capacity(text.len());
            for (index, ch) in text.char_indices() {
                let special = SPECIAL.contains(&ch) || (index == 0 && ch == '~');
                if special && !expands(index, ch) {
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
        let escape = |text| escape(text, None, Leading::Literal);
        assert_eq!(escape("mi carpeta/a&b (1).txt"), r"mi\ carpeta/a\&b\ \(1\).txt");
        assert_eq!(escape("normal-file_1.rs"), "normal-file_1.rs");
    }

    #[test]
    fn typed_home_and_variable_prefixes_survive() {
        let escape = |text| escape(text, None, Leading::Expansion);
        assert_eq!(escape("~/Mis Docs"), r"~/Mis\ Docs");
        assert_eq!(escape("$HOME"), "$HOME");
        assert_eq!(escape("a$b"), r"a\$b");
        assert_eq!(super::escape("$HOME/a$b", Some('"'), Leading::Expansion), "\"$HOME/a\\$b");
    }

    #[test]
    fn a_file_called_like_the_home_directory_or_a_variable_stays_a_file() {
        let escape = |text, quote| escape(text, quote, Leading::Literal);
        assert_eq!(escape("~/", None), r"\~/");
        assert_eq!(escape("~root", None), r"\~root");
        assert_eq!(escape("$HOME", None), r"\$HOME");
        assert_eq!(escape("a~b", None), "a~b");
        assert_eq!(escape("$HOME", Some('"')), "\"\\$HOME");
        assert_eq!(escape("$HOME", Some('\'')), "'$HOME");
    }

    #[test]
    fn what_was_typed_decides_whether_the_start_expands() {
        assert_eq!(Leading::of_typed("~/Do"), Leading::Expansion);
        assert_eq!(Leading::of_typed("\"$HO"), Leading::Expansion);
        assert_eq!(Leading::of_typed(""), Leading::Literal);
        assert_eq!(Leading::of_typed(r"\~"), Leading::Literal);
        assert_eq!(Leading::of_typed("src/"), Leading::Literal);
    }

    #[test]
    fn quoted_words_stay_in_their_quotes() {
        let escape = |text, quote| escape(text, quote, Leading::Literal);
        assert_eq!(escape("mi carpeta", Some('"')), "\"mi carpeta");
        assert_eq!(escape("di \"hola\"", Some('"')), "\"di \\\"hola\\\"");
        assert_eq!(escape("it's", Some('\'')), "'it'\\''s");
    }
}
