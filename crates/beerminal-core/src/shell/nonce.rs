//! The per-session secret that authenticates shell marks.

/// A random token shared only between the terminal and its integrated shell.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionNonce(String);

impl SessionNonce {
    /// Builds a nonce from random bytes supplied by the caller.
    #[must_use]
    pub fn from_random(bytes: [u8; 16]) -> Self {
        Self(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// The text form handed to the shell.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Compares against a candidate without leaking, through timing, how many
    /// leading bytes were right.
    #[must_use]
    pub fn matches(&self, candidate: &[u8]) -> bool {
        let expected = self.0.as_bytes();
        if candidate.len() != expected.len() {
            return false;
        }
        expected
            .iter()
            .zip(candidate)
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
    }
}

impl std::fmt::Debug for SessionNonce {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the secret, not even in debug output or logs.
        formatter.write_str("SessionNonce(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonce_is_hex_of_its_bytes() {
        let nonce = SessionNonce::from_random([0xab; 16]);
        assert_eq!(nonce.as_str(), "ab".repeat(16));
    }

    #[test]
    fn only_the_exact_value_matches() {
        let nonce = SessionNonce::from_random([1; 16]);
        assert!(nonce.matches("01".repeat(16).as_bytes()));
        assert!(!nonce.matches("02".repeat(16).as_bytes()));
        assert!(!nonce.matches(b"01"));
        assert!(!nonce.matches(b""));
    }

    #[test]
    fn debug_output_hides_the_secret() {
        let nonce = SessionNonce::from_random([7; 16]);
        assert!(!format!("{nonce:?}").contains("07"));
    }
}
