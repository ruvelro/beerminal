//! Word boundaries for cursor movement and deletion.

#[derive(PartialEq, Eq, Clone, Copy)]
enum CharClass {
    Space,
    Word,
    Punctuation,
}

fn class_of(ch: char) -> CharClass {
    if ch.is_whitespace() {
        CharClass::Space
    } else if ch.is_alphanumeric() || ch == '_' {
        CharClass::Word
    } else {
        CharClass::Punctuation
    }
}

/// The start of the word before byte offset `from`: skips spaces, then one
/// run of letters or one run of punctuation.
pub(super) fn word_start_before(text: &str, from: usize) -> usize {
    let mut chars = text[..from].char_indices().rev().peekable();
    while chars.next_if(|(_, ch)| class_of(*ch) == CharClass::Space).is_some() {}
    let Some(&(_, first)) = chars.peek() else {
        return 0;
    };
    let class = class_of(first);
    let mut start = from;
    while let Some((index, _)) = chars.next_if(|(_, ch)| class_of(*ch) == class) {
        start = index;
    }
    start
}

/// The end of the word after byte offset `from`.
pub(super) fn word_end_after(text: &str, from: usize) -> usize {
    let mut chars = text[from..].char_indices().peekable();
    while chars.next_if(|(_, ch)| class_of(*ch) == CharClass::Space).is_some() {}
    let Some(&(_, first)) = chars.peek() else {
        return text.len();
    };
    let class = class_of(first);
    while chars.next_if(|(_, ch)| class_of(*ch) == class).is_some() {}
    chars.peek().map_or(text.len(), |(offset, _)| from + offset)
}

/// The end of the argument after byte offset `from`: the blanks before it
/// and everything up to the next blank, so a whole path or option at once.
pub(super) fn argument_end_after(text: &str, from: usize) -> usize {
    let rest = &text[from..];
    let start = rest.find(|ch: char| !ch.is_whitespace()).unwrap_or(rest.len());
    let length = rest[start..].find(char::is_whitespace).unwrap_or(rest.len() - start);
    from + start + length
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_end_at_the_next_blank() {
        let text = "royectos/web --all  x";
        assert_eq!(argument_end_after(text, 0), 12);
        assert_eq!(&text[12..argument_end_after(text, 12)], " --all");
        assert_eq!(argument_end_after(text, 18), text.len());
        assert_eq!(argument_end_after("  ", 0), 2);
    }

    #[test]
    fn words_and_punctuation_are_separate_stops() {
        let text = "git commit --amend src/main.rs";
        assert_eq!(word_start_before(text, text.len()), 28, "rs");
        assert_eq!(word_start_before(text, 28), 27, "the dot");
        assert_eq!(word_start_before(text, 27), 23, "main");
        assert_eq!(word_start_before(text, 11), 4);
        assert_eq!(word_start_before(text, 0), 0);
    }

    #[test]
    fn forward_movement_mirrors_backward() {
        let text = "ls  -la año";
        assert_eq!(word_end_after(text, 0), 2);
        assert_eq!(word_end_after(text, 2), 5);
        assert_eq!(word_end_after(text, 5), 7);
        assert_eq!(word_end_after(text, 7), text.len());
        assert_eq!(word_end_after(text, text.len()), text.len());
    }
}
