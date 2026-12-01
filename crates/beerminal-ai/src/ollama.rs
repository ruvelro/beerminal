//! A model running on this machine with Ollama.

use beerminal_core::diagnosis::Diagnosis;
use beerminal_core::ports::{AiError, AiProvider, AiRequest};
use serde_json::json;

use crate::http::{post_json, status_error};
use crate::reply::diagnosis_from_text;

const DEFAULT_ENDPOINT: &str = "http://localhost:11434";

pub(crate) struct Ollama {
    model: Option<String>,
    endpoint: String,
}

impl Ollama {
    pub(crate) fn new(model: Option<String>, endpoint: Option<String>) -> Self {
        Self { model, endpoint: endpoint.unwrap_or_else(|| DEFAULT_ENDPOINT.to_owned()) }
    }
}

impl AiProvider for Ollama {
    fn label(&self) -> String {
        format!("Ollama ({})", self.model.as_deref().unwrap_or("sin modelo"))
    }

    fn diagnose(&self, request: &AiRequest) -> Result<Diagnosis, AiError> {
        let model = self.model.as_deref().ok_or_else(|| {
            AiError::NotConfigured("falta ai.model en la configuración".to_owned())
        })?;
        let body = json!({
            "model": model,
            "messages": [
                {"role": "system", "content": request.system},
                {"role": "user", "content": request.message},
            ],
            "stream": false,
            "format": "json",
        });
        let response = post_json(&format!("{}/api/chat", self.endpoint), &[], &body)?;
        if response.status != 200 {
            return Err(status_error(&response));
        }
        let text = response.body["message"]["content"]
            .as_str()
            .ok_or_else(|| AiError::InvalidReply("it has no text".to_owned()))?;
        diagnosis_from_text(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::serve_once;
    use serde_json::Value;

    #[test]
    fn the_request_follows_ollamas_protocol_and_the_answer_is_read() {
        let reply = json!({"message": {"role": "assistant", "content": "{\"explanation\":\"Permiso denegado.\",\"action\":\"command\",\"command\":\"chmod +x run.sh\"}"}});
        let (endpoint, received) = serve_once(200, &reply.to_string());
        let provider = Ollama::new(Some("llama".to_owned()), Some(endpoint));
        let request = AiRequest { system: "s".to_owned(), message: "m".to_owned() };
        assert!(provider.diagnose(&request).unwrap().action.is_some());

        let received = received.recv().unwrap();
        assert!(received.head.starts_with("POST /api/chat "), "{}", received.head);
        assert_eq!(received.header("authorization"), None, "no key is sent to a local model");
        let body: Value = serde_json::from_str(&received.body).unwrap();
        assert_eq!((body["stream"].clone(), body["format"].clone()), (json!(false), json!("json")));
    }

    #[test]
    fn server_errors_are_reported() {
        let (endpoint, _received) = serve_once(404, "{\"error\": \"model 'x' not found\"}");
        let provider = Ollama::new(Some("x".to_owned()), Some(endpoint));
        let request = AiRequest { system: String::new(), message: String::new() };
        let error = provider.diagnose(&request).unwrap_err();
        assert!(
            matches!(&error, AiError::Network(text) if text.contains("not found")),
            "{error:?}"
        );
    }
}
