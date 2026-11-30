//! Validated theme names.

/// A theme name that is safe to use as a file name.
///
/// Names come from the user's configuration and are turned into paths, so
/// anything that could escape the themes directory is rejected.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ThemeName(String);

impl ThemeName {
    const MAX_LEN: usize = 64;

    /// Accepts lowercase letters, digits, `-` and `_`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let valid_char =
            |ch: char| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_';
        let valid = !raw.is_empty() && raw.len() <= Self::MAX_LEN && raw.chars().all(valid_char);
        valid.then(|| Self(raw.to_owned()))
    }

    /// A known-valid name, for the constants of built-in themes.
    pub(crate) fn from_builtin(name: &'static str) -> Self {
        debug_assert!(
            Self::parse(name).is_some(),
            "invalid built-in theme name {name}"
        );
        Self(name.to_owned())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_simple_names() {
        assert!(ThemeName::parse("solarized-dark").is_some());
        assert!(ThemeName::parse("my_theme_2").is_some());
    }

    #[test]
    fn rejects_path_tricks_and_odd_characters() {
        for bad in [
            "",
            "../secret",
            "a/b",
            "a.toml",
            "Dark",
            "con espacio",
            "a\0b",
            "~",
        ] {
            assert!(ThemeName::parse(bad).is_none(), "{bad:?}");
        }
        assert!(ThemeName::parse(&"a".repeat(65)).is_none());
    }
}
