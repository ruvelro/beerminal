//! URLs that are safe to hand to the operating system.

const ALLOWED_SCHEMES: [&str; 3] = ["https://", "http://", "file://"];
const FILE_SCHEME: &str = "file://";
const MAX_LEN: usize = 2048;

/// A URL with an allowed scheme and no control characters.
///
/// Terminal output is untrusted: only web and file links are accepted, so
/// that clicking text can never launch an arbitrary application handler.
/// A file link must only ever be shown, never opened: opening a script or an
/// application runs it. [`SafeUrl::local_path`] gives the path to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafeUrl(String);

impl SafeUrl {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let scheme = ALLOWED_SCHEMES.iter().find(|scheme| raw.starts_with(**scheme))?;
        let has_body = raw.len() > scheme.len();
        let clean = !raw.chars().any(|ch| ch.is_control() || ch.is_whitespace());
        (has_body && clean && raw.len() <= MAX_LEN).then(|| Self(raw.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// For a `file://` link to this machine, the absolute path it names.
    ///
    /// `None` for web links, for another host's files, and for paths that
    /// are not absolute or hide control characters behind `%XX`.
    #[must_use]
    pub fn local_path(&self) -> Option<String> {
        let rest = self.0.strip_prefix(FILE_SCHEME)?;
        let path = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded = percent_decoded(path)?;
        (decoded.starts_with('/') && !decoded.chars().any(char::is_control)).then_some(decoded)
    }

    pub(super) fn schemes() -> &'static [&'static str] {
        &ALLOWED_SCHEMES
    }
}

/// `text` with its `%XX` escapes resolved; `None` if one is malformed or the
/// result is not UTF-8.
fn percent_decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        if byte == b'%' {
            let digits = std::str::from_utf8(tail.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
            rest = tail.get(2..)?;
        } else {
            bytes.push(byte);
            rest = tail;
        }
    }
    String::from_utf8(bytes).ok()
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

    #[test]
    fn only_local_absolute_file_links_name_a_path() {
        let path = |raw: &str| SafeUrl::parse(raw).and_then(|url| url.local_path());
        assert_eq!(path("file:///tmp/x.txt").as_deref(), Some("/tmp/x.txt"));
        assert_eq!(path("file://localhost/tmp/x.txt").as_deref(), Some("/tmp/x.txt"));
        assert_eq!(
            path("file:///tmp/mi%20carpeta/a%C3%B1o").as_deref(),
            Some("/tmp/mi carpeta/año")
        );
        for raw in [
            "https://example.com/tmp/x",
            "file://otro-host/tmp/x",
            "file://-R",
            "file:///tmp/x%0Ay",
            "file:///tmp/x%",
            "file:///tmp/x%zz",
            "file:///tmp/%ff",
        ] {
            assert_eq!(path(raw), None, "{raw}");
        }
    }
}
