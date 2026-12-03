//! Port for signing in to a provider's account through the browser.

use crate::config::AiProviderKind;

use super::AiError;

/// Browser sign-in for the providers that offer it. Credentials never pass
/// through the interface: the adapter keeps them where it sees fit.
pub trait AiAccounts: Send + Sync {
    /// What the account row of the settings shows for `provider`, worked
    /// out without network access; `None` if it has no sign-in.
    fn status(&self, provider: AiProviderKind) -> Option<String>;

    /// Signs in through the browser and returns a message for the user.
    /// Blocks until the user finishes in the browser or the attempt expires,
    /// so it is called from a background thread.
    fn sign_in(&self, provider: AiProviderKind) -> Result<String, AiError>;

    /// Signs out, revoking the credentials where the provider allows it,
    /// and returns a message for the user. Also blocks.
    fn sign_out(&self, provider: AiProviderKind) -> Result<String, AiError>;
}

/// No sign-in for anyone.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoAiAccounts;

impl AiAccounts for NoAiAccounts {
    fn status(&self, _provider: AiProviderKind) -> Option<String> {
        None
    }

    fn sign_in(&self, _provider: AiProviderKind) -> Result<String, AiError> {
        Err(AiError::NotConfigured("este proveedor no tiene inicio de sesión".to_owned()))
    }

    fn sign_out(&self, provider: AiProviderKind) -> Result<String, AiError> {
        self.sign_in(provider)
    }
}
