//! Telling the arguments of a command from its options.

/// The options of a command that are understood: anything else means the
/// line is not read, rather than read wrong.
pub(super) struct Options {
    /// Options that stand alone.
    pub flags: &'static [&'static str],
    /// Options followed by a value, in the next word or after `=`.
    pub valued: &'static [&'static str],
}

impl Options {
    /// The arguments in `words` that are not options. `None` when an option
    /// is unknown or lacks its value, or when an argument starts with a dash
    /// (the next command would take it for an option).
    pub(super) fn positionals<'a>(&self, words: &[&'a str]) -> Option<Vec<&'a str>> {
        let mut found = Vec::new();
        let mut options_ended = false;
        let mut words = words.iter().copied();
        while let Some(word) = words.next() {
            if options_ended || !word.starts_with('-') {
                if word.starts_with('-') {
                    return None;
                }
                found.push(word);
            } else if word == "--" {
                options_ended = true;
            } else if self.takes_next_word(word)? {
                words.next()?;
            }
        }
        Some(found)
    }

    /// Whether the option `word` keeps its value in the next word. `None`
    /// for an option that is not known.
    fn takes_next_word(&self, word: &str) -> Option<bool> {
        if self.flags.contains(&word) {
            return Some(false);
        }
        if self.valued.contains(&word) {
            return Some(true);
        }
        if let Some((name, _value)) = word.split_once('=') {
            return self.valued.contains(&name).then_some(false);
        }
        if word.starts_with("--") {
            return None;
        }
        // Several short options in one word: "-pm 755", "-pv", "-m755".
        let letters: Vec<char> = word.chars().skip(1).collect();
        for (index, letter) in letters.iter().enumerate() {
            let short = format!("-{letter}");
            if self.valued.contains(&short.as_str()) {
                return Some(index + 1 == letters.len());
            }
            if !self.flags.contains(&short.as_str()) {
                return None;
            }
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: Options = Options { flags: &["-p", "-v", "--quiet"], valued: &["-m", "--mode"] };

    #[test]
    fn options_and_their_values_are_skipped() {
        let read = |words: &[&'static str]| OPTIONS.positionals(words);
        assert_eq!(read(&["-p", "a"]), Some(vec!["a"]));
        assert_eq!(read(&["-pv", "--quiet", "a", "b"]), Some(vec!["a", "b"]));
        assert_eq!(read(&["-m", "755", "a"]), Some(vec!["a"]));
        assert_eq!(read(&["-pm", "755", "a"]), Some(vec!["a"]));
        assert_eq!(read(&["-m755", "--mode=700", "a"]), Some(vec!["a"]));
        assert_eq!(read(&["--", "a"]), Some(vec!["a"]));
        assert_eq!(read(&[]), Some(vec![]));
    }

    #[test]
    fn what_is_not_understood_is_not_guessed() {
        let read = |words: &[&'static str]| OPTIONS.positionals(words);
        assert_eq!(read(&["-x", "a"]), None, "unknown");
        assert_eq!(read(&["-px", "a"]), None, "unknown among known ones");
        assert_eq!(read(&["--other", "a"]), None);
        assert_eq!(read(&["--quiet=yes", "a"]), None, "takes no value");
        assert_eq!(read(&["a", "-m"]), None, "value missing");
        assert_eq!(read(&["--", "-a"]), None, "would be read as an option");
    }
}
