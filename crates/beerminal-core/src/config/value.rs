//! Format-independent configuration values and their errors.

/// A raw configuration value, as read from any file format.
#[derive(Debug, Clone, PartialEq)]
pub enum ConfigValue {
    Text(String),
    Number(f64),
    Flag(bool),
}

/// Why a configuration entry was not applied.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ConfigError {
    #[error("unknown setting \"{0}\"")]
    UnknownKey(String),
    #[error("\"{key}\" must be {expected}")]
    Invalid { key: String, expected: &'static str },
}

impl ConfigError {
    pub(super) fn invalid(key: &str, expected: &'static str) -> Self {
        Self::Invalid {
            key: key.to_owned(),
            expected,
        }
    }
}
