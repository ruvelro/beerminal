//! The explanation of an answer that is still arriving, so that it can be
//! shown while the model writes it.

use super::proposal::shown_explanation;

const KEY: &str = "\"explanation\"";

/// The text of the `explanation` field of a JSON reply that may be cut
/// short anywhere, cleaned as the final one would be. `None` until the
/// field's text has started. It is only a preview: what counts is the
/// complete reply, checked as usual.
#[must_use]
pub fn explanation_so_far(json: &str) -> Option<String> {
    let start = text_start(json)?;
    let mut text = String::new();
    let mut chars = json[start..].chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => text.push('\n'),
                Some('t') => text.push('\t'),
                Some('u') => match unicode_escape(&mut chars) {
                    Some(decoded) => text.push(decoded),
                    None => break,
                },
                Some('b' | 'f' | 'r') => {}
                Some(other) => text.push(other),
                None => break,
            },
            _ => text.push(ch),
        }
    }
    Some(shown_explanation(&text))
}

/// Where the field's text begins: just after the opening quote of its value.
fn text_start(json: &str) -> Option<usize> {
    let after_key = json.find(KEY)? + KEY.len();
    let rest = &json[after_key..];
    let colon = rest.find(|ch: char| !ch.is_whitespace())?;
    let after_colon = rest[colon..].strip_prefix(':')?;
    let quote = after_colon.find(|ch: char| !ch.is_whitespace())?;
    after_colon[quote..].starts_with('"').then(|| after_key + colon + 1 + quote + 1)
}

/// The character of a `\uXXXX` escape (and of its pair, for characters
/// outside the basic plane). `None` if it is not complete yet; an invalid
/// one becomes the replacement character.
fn unicode_escape(chars: &mut std::str::Chars<'_>) -> Option<char> {
    let first = hex4(chars)?;
    if !(0xD800..0xDC00).contains(&first) {
        return Some(char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER));
    }
    if chars.next()? != '\\' || chars.next()? != 'u' {
        return Some(char::REPLACEMENT_CHARACTER);
    }
    let second = hex4(chars)?;
    let code = 0x10000 + ((first - 0xD800) << 10) + second.wrapping_sub(0xDC00);
    Some(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER))
}

fn hex4(chars: &mut std::str::Chars<'_>) -> Option<u32> {
    let digits: String = chars.take(4).collect();
    if digits.len() < 4 {
        return None;
    }
    Some(u32::from_str_radix(&digits, 16).unwrap_or(0xFFFD))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_until_the_text_starts() {
        assert_eq!(explanation_so_far(""), None);
        assert_eq!(explanation_so_far("{\n  \"explanation\""), None);
        assert_eq!(explanation_so_far("{\"explanation\": "), None);
        assert_eq!(explanation_so_far("{\"explanation\": \""), Some(String::new()));
    }

    #[test]
    fn the_text_grows_as_it_arrives() {
        let reply = "{\n  \"explanation\": \"Has escrito «buidl».\",\n  \"action\": \"command\"}";
        let mut shown = Vec::new();
        for end in (0..=reply.len()).filter(|end| reply.is_char_boundary(*end)) {
            shown.push(explanation_so_far(&reply[..end]).unwrap_or_default());
        }
        assert!(shown.windows(2).all(|pair| pair[1].starts_with(&pair[0])));
        assert_eq!(shown.last().unwrap(), "Has escrito «buidl».");
    }

    #[test]
    fn escapes_are_decoded_and_half_escapes_wait() {
        assert_eq!(
            explanation_so_far(r#"{"explanation":"usa \"build\" y \\"#).unwrap(),
            "usa \"build\" y \\"
        );
        assert_eq!(explanation_so_far(r#"{"explanation":"aá🍺 b"#).unwrap(), "aá🍺 b");
        assert_eq!(explanation_so_far(r#"{"explanation":"a\u00"#).unwrap(), "a");
        assert_eq!(explanation_so_far(r#"{"explanation":"a\"#).unwrap(), "a");
    }

    #[test]
    fn control_characters_are_removed_as_in_the_final_answer() {
        assert_eq!(explanation_so_far("{\"explanation\":\"a\\u001b[31mb\\nc").unwrap(), "a[31mbc");
    }
}
