//! Port for secrets kept by the operating system.

/// Read-only access to stored secrets such as API keys. The program never
/// writes them: the user stores them with the system's own tools.
pub trait SecretStore: Send + Sync {
    /// The secret stored for `account`, if there is one.
    fn secret(&self, account: &str) -> Option<String>;
}
