//! Port for secrets kept by the operating system.

/// Access to stored secrets such as API keys. A secret is only written
/// when the user types it into the settings panel; it never goes to the
/// configuration file or to a log.
pub trait SecretStore: Send + Sync {
    /// The secret stored for `account`, if there is one.
    fn secret(&self, account: &str) -> Option<String>;

    /// Stores `secret` for `account`, replacing a previous one. The error
    /// is a reason to show to the user.
    fn store(&self, account: &str, secret: &str) -> Result<(), String>;
}
