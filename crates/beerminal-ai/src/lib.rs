//! Language model providers for the diagnosis of failed commands, and the
//! browser sign-ins of those that offer one.
//!
//! Each provider implements the core's [`AiProvider`] port with a single
//! blocking HTTP request: one question, one answer, no tools and no loop.

#![forbid(unsafe_code)]

mod anthropic;
mod chatgpt;
mod http;
mod ollama;
mod openai;
mod reply;
mod sign_in;

use std::path::PathBuf;
use std::sync::Arc;

use beerminal_core::config::{AiProviderKind, Config};
use beerminal_core::ports::{AiAccounts, AiError, AiProvider, SecretStore, UrlOpener};

use chatgpt::{ChatGpt, ChatGptProvider, CredentialFile};
use sign_in::openrouter::OpenRouterSignIn;

/// Everything the providers and sign-ins need from the outside.
pub struct Ai {
    secrets: Arc<dyn SecretStore>,
    opener: Arc<dyn UrlOpener + Send + Sync>,
    home: Option<PathBuf>,
    chatgpt: Arc<ChatGpt>,
}

impl Ai {
    /// `chatgpt_credentials` is the file that keeps the ChatGPT sign-in;
    /// without it that sign-in cannot be kept.
    #[must_use]
    pub fn new(
        secrets: Arc<dyn SecretStore>,
        opener: Arc<dyn UrlOpener + Send + Sync>,
        home: Option<PathBuf>,
        chatgpt_credentials: Option<PathBuf>,
    ) -> Self {
        let chatgpt = Arc::new(ChatGpt::new(CredentialFile::new(chatgpt_credentials)));
        Self { secrets, opener, home, chatgpt }
    }

    /// Builds the provider selected in `config`, or `None` if the feature is
    /// off. Credentials are read only when a request is made.
    #[must_use]
    pub fn provider(&self, config: &Config) -> Option<Arc<dyn AiProvider>> {
        let model = config.ai_model.clone();
        let endpoint = config.ai_endpoint.clone();
        let secrets = Arc::clone(&self.secrets);
        let provider: Arc<dyn AiProvider> = match config.ai_provider {
            AiProviderKind::None => return None,
            AiProviderKind::Anthropic => {
                let ant = sign_in::ant::program(self.home.as_deref());
                Arc::new(anthropic::Anthropic::new(model, endpoint, secrets, ant))
            }
            AiProviderKind::OpenAi => {
                Arc::new(openai::OpenAiCompatible::new(model, endpoint, secrets))
            }
            AiProviderKind::OpenRouter => {
                Arc::new(openai::OpenAiCompatible::openrouter(model, endpoint, secrets))
            }
            AiProviderKind::Ollama => Arc::new(ollama::Ollama::new(model, endpoint)),
            AiProviderKind::ChatGpt => {
                Arc::new(ChatGptProvider::new(Arc::clone(&self.chatgpt), model))
            }
        };
        Some(provider)
    }
}

impl std::fmt::Debug for Ai {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Nothing secret is printed: only where things are.
        formatter.debug_struct("Ai").field("home", &self.home).finish_non_exhaustive()
    }
}

impl AiAccounts for Ai {
    fn status(&self, provider: AiProviderKind) -> Option<String> {
        let home = self.home.as_deref();
        let has_key = |account| self.secrets.secret(account).is_some();
        let status = match provider {
            AiProviderKind::None | AiProviderKind::OpenAi | AiProviderKind::Ollama => return None,
            AiProviderKind::ChatGpt => self.chatgpt.status(),
            AiProviderKind::OpenRouter if has_key("openrouter") => {
                "conectado: clave en el llavero · Intro: conectar de nuevo".to_owned()
            }
            AiProviderKind::OpenRouter => "Intro: conectar con OpenRouter".to_owned(),
            AiProviderKind::Anthropic if has_key("anthropic") => {
                "se usa la clave del llavero".to_owned()
            }
            AiProviderKind::Anthropic if sign_in::ant::program(home).is_none() => {
                "instala ant (brew install anthropics/tap/ant) para iniciar sesión".to_owned()
            }
            AiProviderKind::Anthropic if sign_in::ant::has_sign_in(home) => {
                "sesión de Console (ant) · Intro: iniciarla de nuevo".to_owned()
            }
            AiProviderKind::Anthropic => "Intro: iniciar sesión en Claude Console".to_owned(),
        };
        Some(status)
    }

    fn sign_in(&self, provider: AiProviderKind) -> Result<String, AiError> {
        match provider {
            AiProviderKind::ChatGpt => self.chatgpt.sign_in(self.opener.as_ref()),
            AiProviderKind::OpenRouter => {
                OpenRouterSignIn::default().run(self.opener.as_ref(), self.secrets.as_ref())
            }
            AiProviderKind::Anthropic => {
                let program = sign_in::ant::program(self.home.as_deref()).ok_or_else(|| {
                    AiError::NotConfigured(
                        "instala ant con: brew install anthropics/tap/ant".to_owned(),
                    )
                })?;
                sign_in::ant::login(&program, Arc::clone(&self.opener))
            }
            AiProviderKind::None | AiProviderKind::OpenAi | AiProviderKind::Ollama => {
                Err(AiError::NotConfigured("este proveedor no tiene inicio de sesión".to_owned()))
            }
        }
    }

    fn sign_out(&self, provider: AiProviderKind) -> Result<String, AiError> {
        match provider {
            AiProviderKind::ChatGpt => self.chatgpt.sign_out(),
            AiProviderKind::OpenRouter => Err(AiError::NotConfigured(
                "la clave sigue en el llavero; para anularla, bórrala en openrouter.ai/settings/keys"
                    .to_owned(),
            )),
            // `ant auth logout` would also sign out every other tool using it.
            AiProviderKind::Anthropic => Err(AiError::NotConfigured(
                "cierra la sesión con «ant auth logout» (afecta a todo lo que use ant)".to_owned(),
            )),
            AiProviderKind::None | AiProviderKind::OpenAi | AiProviderKind::Ollama => {
                self.sign_in(provider)
            }
        }
    }
}

#[cfg(test)]
mod test_server;
