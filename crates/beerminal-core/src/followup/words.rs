//! Splitting a typed line into words without interpreting it.

/// Characters that make a line more than one plain command, or a word more
/// than one name: nothing is offered for lines that have them unquoted.
const SPECIAL: &[char] = &[';', '|', '&', '<', '>', '(', ')', '{', '}', '*', '?', '[', ']', '`'];

/// Splits a plain command into its words, as typed. `None` when the line is
/// not one plain command (pipes, lists, globs, substitutions, open quotes).
pub(super) fn raw_words(line: &str) -> Option<Vec<&str>> {
    let mut words = Vec::new();
    let mut start = None;
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, ch) {
            (_, '\n') => return None,
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('\''), _) => {}
            (_, '\\') => escaped = true,
            (_, '`' | '$') => return None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(ch),
            (None, _) if SPECIAL.contains(&ch) => return None,
            (None, _) if ch.is_whitespace() => {
                if let Some(from) = start.take() {
                    words.push(&line[from..index]);
                }
                continue;
            }
            (None, _) => {}
        }
        start.get_or_insert(index);
    }
    if quote.is_some() || escaped {
        return None;
    }
    if let Some(from) = start {
        words.push(&line[from..]);
    }
    Some(words)
}
