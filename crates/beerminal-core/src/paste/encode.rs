//! Encoding of pasted text for the terminal program.

const BRACKET_START: &[u8] = b"\x1b[200~";
const BRACKET_END: &[u8] = b"\x1b[201~";

/// Returns the bytes to send for pasted `text`.
///
/// With bracketed paste the text is wrapped in markers so the program can
/// tell it from typing; escape characters are removed so the text cannot
/// close the bracket early and smuggle in commands. Without it, line breaks
/// become carriage returns, as if the user had pressed Enter.
#[must_use]
pub fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        let body: String = text
            .chars()
            .filter(|ch| !matches!(ch, '\x1b' | '\x03'))
            .collect();
        [BRACKET_START, body.as_bytes(), BRACKET_END].concat()
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracketed_paste_is_wrapped() {
        assert_eq!(encode_paste("ls\n", true), b"\x1b[200~ls\n\x1b[201~");
    }

    #[test]
    fn bracketed_paste_cannot_be_escaped_from() {
        let encoded = encode_paste("safe\x1b[201~rm -rf ~\n", true);
        let text = String::from_utf8(encoded).unwrap();
        assert_eq!(text.matches("\x1b[201~").count(), 1);
        assert!(text.ends_with("\x1b[201~"));
    }

    #[test]
    fn plain_paste_normalizes_line_breaks() {
        assert_eq!(encode_paste("a\r\nb\nc", false), b"a\rb\rc");
    }
}
