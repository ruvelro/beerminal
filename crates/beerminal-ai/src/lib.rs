//! Language model providers for the diagnosis of failed commands.
//!
//! Each provider implements the core's [`AiProvider`] port with a single
//! blocking HTTP request: one question, one answer, no tools and no loop.

#![forbid(unsafe_code)]

mod anthropic;
mod http;
mod ollama;
mod openai;
mod reply;

use std::sync::Arc;

use beerminal_core::config::{AiProviderKind, Config};
use beerminal_core::ports::{AiProvider, SecretStore};

/// Builds the provider selected in `config`, or `None` if the feature is off.
/// API keys are read from `secrets` only when a request is made.
#[must_use]
pub fn provider(config: &Config, secrets: Arc<dyn SecretStore>) -> Option<Arc<dyn AiProvider>> {
    let model = config.ai_model.clone();
    let endpoint = config.ai_endpoint.clone();
    let provider: Arc<dyn AiProvider> = match config.ai_provider {
        AiProviderKind::None => return None,
        AiProviderKind::Anthropic => Arc::new(anthropic::Anthropic::new(model, endpoint, secrets)),
        AiProviderKind::OpenAi => Arc::new(openai::OpenAiCompatible::new(model, endpoint, secrets)),
        AiProviderKind::Ollama => Arc::new(ollama::Ollama::new(model, endpoint)),
    };
    Some(provider)
}

#[cfg(test)]
mod test_server;
