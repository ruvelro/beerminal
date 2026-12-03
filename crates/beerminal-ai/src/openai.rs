//! Any service that speaks the OpenAI chat completions protocol, OpenRouter
//! among them.

use std::sync::Arc;

use beerminal_core::diagnosis::Diagnosis;
use beerminal_core::ports::{AiError, AiProvider, AiRequest, SecretStore};
use serde_json::json;

use crate::http::{post_json, status_error};
use crate::reply::diagnosis_from_text;

/// Where a service is and how to address it.
struct Service {
    /// Shown to the user; `None` shows the endpoint instead.
    name: Option<&'static str>,
    endpoint: &'static str,
    /// The account under which its API key is stored.
    key_account: &'static str,
    /// The model to use when none is configured.
    default_model: Option<&'static str>,
    /// Sent with every request.
    headers: &'static [(&'static str, &'static str)],
}

const OPENAI: Service = Service {
    name: None,
    endpoint: "https://api.openai.com/v1",
    key_account: "openai",
    default_model: None,
    headers: &[],
};

/// OpenRouter picks a model for each request unless one is configured.
const OPENROUTER: Service = Service {
    name: Some("OpenRouter"),
    endpoint: "https://openrouter.ai/api/v1",
    key_account: "openrouter",
    default_model: Some("openrouter/auto"),
    // How OpenRouter credits requests to an application.
    headers: &[("http-referer", "https://github.com/ruvelro/beerminal"), ("x-title", "Beerminal")],
};

pub(crate) struct OpenAiCompatible {
    service: &'static Service,
    model: Option<String>,
    endpoint: String,
    secrets: Arc<dyn SecretStore>,
}

impl OpenAiCompatible {
    pub(crate) fn new(
        model: Option<String>,
        endpoint: Option<String>,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        Self::with_service(&OPENAI, model, endpoint, secrets)
    }

    pub(crate) fn openrouter(
        model: Option<String>,
        endpoint: Option<String>,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        Self::with_service(&OPENROUTER, model, endpoint, secrets)
    }

    fn with_service(
        service: &'static Service,
        model: Option<String>,
        endpoint: Option<String>,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        let model = model.or_else(|| service.default_model.map(str::to_owned));
        let endpoint = endpoint.unwrap_or_else(|| service.endpoint.to_owned());
        Self { service, model, endpoint, secrets }
    }
}

impl AiProvider for OpenAiCompatible {
    fn label(&self) -> String {
        let name = self.service.name.unwrap_or(&self.endpoint);
        format!("{name} ({})", self.model.as_deref().unwrap_or("sin modelo"))
    }

    fn diagnose(&self, request: &AiRequest) -> Result<Diagnosis, AiError> {
        let model = self.model.as_deref().ok_or_else(|| {
            AiError::NotConfigured("falta ai.model en la configuración".to_owned())
        })?;
        // Local servers usually need no key; hosted ones will answer 401 without it.
        let mut headers: Vec<(&str, String)> = self
            .secrets
            .secret(self.service.key_account)
            .map(|key| ("authorization", format!("Bearer {key}")))
            .into_iter()
            .collect();
        headers
            .extend(self.service.headers.iter().map(|(name, value)| (*name, (*value).to_owned())));
        let body = json!({
            "model": model,
            "messages": [
                {"role": "system", "content": request.system},
                {"role": "user", "content": request.message},
            ],
            "response_format": {"type": "json_object"},
        });
        let response = post_json(&format!("{}/chat/completions", self.endpoint), &headers, &body)?;
        if response.status != 200 {
            return Err(status_error(&response));
        }
        let text = response.body["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| AiError::InvalidReply("it has no text".to_owned()))?;
        diagnosis_from_text(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{serve_once, FixedSecrets};
    use serde_json::Value;

    #[test]
    fn the_request_follows_the_chat_protocol_and_the_answer_is_read() {
        let reply = json!({"choices": [{"message": {"role": "assistant", "content": "{\"explanation\":\"Falta el archivo.\",\"action\":\"none\"}"}}]});
        let (endpoint, received) = serve_once(200, &reply.to_string());
        let provider = OpenAiCompatible::new(
            Some("modelo-x".to_owned()),
            Some(format!("{endpoint}/v1")),
            Arc::new(FixedSecrets(Some("clave".to_owned()))),
        );
        let request = AiRequest { system: "s".to_owned(), message: "m".to_owned() };
        assert_eq!(provider.diagnose(&request).unwrap().explanation, "Falta el archivo.");

        let received = received.recv().unwrap();
        assert!(received.head.starts_with("POST /v1/chat/completions "), "{}", received.head);
        assert_eq!(received.header("authorization").as_deref(), Some("Bearer clave"));
        let body: Value = serde_json::from_str(&received.body).unwrap();
        assert_eq!(body["model"], "modelo-x");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "m");
    }

    #[test]
    fn openrouter_names_the_application_and_routes_by_default() {
        let reply = json!({"choices": [{"message": {"content": "{\"explanation\":\"x\",\"action\":\"none\"}"}}]});
        let (endpoint, received) = serve_once(200, &reply.to_string());
        let provider = OpenAiCompatible::openrouter(
            None,
            Some(endpoint),
            Arc::new(FixedSecrets(Some("sk-or".to_owned()))),
        );
        assert_eq!(provider.label(), "OpenRouter (openrouter/auto)");
        let request = AiRequest { system: "s".to_owned(), message: "m".to_owned() };
        provider.diagnose(&request).unwrap();
        let received = received.recv().unwrap();
        assert_eq!(received.header("authorization").as_deref(), Some("Bearer sk-or"));
        assert_eq!(received.header("x-title").as_deref(), Some("Beerminal"));
        let body: Value = serde_json::from_str(&received.body).unwrap();
        assert_eq!(body["model"], "openrouter/auto");
    }

    #[test]
    fn a_model_must_be_configured() {
        let provider = OpenAiCompatible::new(None, None, Arc::new(FixedSecrets(None)));
        let request = AiRequest { system: String::new(), message: String::new() };
        assert!(matches!(provider.diagnose(&request), Err(AiError::NotConfigured(_))));
    }
}
