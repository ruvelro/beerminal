//! Recognises secrets by their well-known shapes.

/// Prefixes of tokens issued by common services, with their minimum total length.
const TOKEN_PREFIXES: &[(&str, usize)] = &[
    ("ghp_", 30),
    ("gho_", 30),
    ("ghu_", 30),
    ("ghs_", 30),
    ("ghr_", 30),
    ("github_pat_", 30),
    ("glpat-", 20),
    ("xoxb-", 20),
    ("xoxp-", 20),
    ("xoxa-", 20),
    ("sk-", 24),
    ("AKIA", 20),
    ("eyJ", 40),
];

/// Replaces every recognised token inside `word` with `mask`.
pub(super) fn mask_known_tokens(word: &str, mask: &str) -> String {
    let mut output = String::with_capacity(word.len());
    let mut rest = word;
    while let Some((start, end)) = find_token(rest) {
        output.push_str(&rest[..start]);
        output.push_str(mask);
        rest = &rest[end..];
    }
    output.push_str(rest);
    output
}

/// Finds the first token in `text`: a known prefix at a word boundary,
/// followed by enough token characters.
fn find_token(text: &str) -> Option<(usize, usize)> {
    TOKEN_PREFIXES
        .iter()
        .filter_map(|(prefix, min_len)| {
            text.match_indices(prefix).find_map(|(start, _)| {
                let at_boundary = text[..start]
                    .chars()
                    .next_back()
                    .is_none_or(|ch| !is_token_char(ch));
                let len = text[start..]
                    .chars()
                    .take_while(|ch| is_token_char(*ch))
                    .count();
                (at_boundary && len >= *min_len).then_some((start, start + len))
            })
        })
        .min()
}

fn is_token_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_enough_prefixed_strings_are_tokens() {
        let token = format!("sk-{}", "x".repeat(40));
        assert_eq!(mask_known_tokens(&format!("key={token};"), "*"), "key=*;");
    }

    #[test]
    fn short_or_embedded_lookalikes_are_not() {
        for word in [
            "sk-short",
            "risk-assessment-of-the-new-design-plan",
            "AKIA",
            "task-list",
        ] {
            assert_eq!(mask_known_tokens(word, "*"), word);
        }
    }
}
