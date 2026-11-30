//! URLs that are safe to hand to the operating system.

const ALLOWED_SCHEMES: [&str; 3] = ["https://", "http://", "file://"];
const MAX_LEN: usize = 2048;

/// A URL with an allowed scheme and no control characters.
///
/// Terminal output is untrusted: only web and file links may be opened, so
/// that clicking text can never launch an arbitrary application handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafeUrl(String);

impl SafeUrl {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let scheme = ALLOWED_SCHEMES
            .iter()
            .find(|scheme| raw.starts_with(**scheme))?;
        let has_body = raw.len() > scheme.len();
        let clean = !raw.chars().any(|ch| ch.is_control() || ch.is_whitespace());
        (has_body && clean && raw.len() <= MAX_LEN).then(|| Self(raw.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(super) fn schemes() -> &'static [&'static str] {
        &ALLOWED_SCHEMES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_web_and_file_urls() {
        assert!(SafeUrl::parse("https://example.com/a?b=1").is_some());
        assert!(SafeUrl::parse("http://localhost:8080").is_some());
        assert!(SafeUrl::parse("file:///tmp/x.txt").is_some());
    }

    #[test]
    fn rejects_other_schemes_and_malformed_input() {
        let bad = [
            "javascript:alert(1)",
            "ssh://host",
            "x-apple-helpbasic://x",
            "https://",
            "https://a b",
            "https://a\x1b[0m",
            "example.com",
        ];
        for raw in bad {
            assert!(SafeUrl::parse(raw).is_none(), "{raw}");
        }
        assert!(SafeUrl::parse(&format!("https://{}", "a".repeat(3000))).is_none());
    }
}
