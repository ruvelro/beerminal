//! Port for the language model that diagnoses failed commands.

use crate::diagnosis::Diagnosis;

/// What is sent to the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiRequest {
    /// Instructions for the model.
    pub system: String,
    /// The failed command and its context.
    pub message: String,
}

/// Why no diagnosis was obtained.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AiError {
    #[error("{0}")]
    NotConfigured(String),
    #[error("could not reach the provider: {0}")]
    Network(String),
    #[error("the provider declined the request: {0}")]
    Refused(String),
    #[error("the provider's answer could not be used: {0}")]
    InvalidReply(String),
}

/// A provider of diagnoses. Called from a background thread, since it blocks
/// for as long as the model takes to answer.
pub trait AiProvider: Send + Sync {
    /// A short name of the provider and model, shown to the user.
    fn label(&self) -> String;

    fn diagnose(&self, request: &AiRequest) -> Result<Diagnosis, AiError>;

    /// Like [`AiProvider::diagnose`], calling `progress` with the reply
    /// written so far while it arrives, for providers that can stream it.
    /// The reply is untrusted and incomplete: only for a preview.
    fn diagnose_streaming(
        &self,
        request: &AiRequest,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Diagnosis, AiError> {
        let _ = progress;
        self.diagnose(request)
    }
}
