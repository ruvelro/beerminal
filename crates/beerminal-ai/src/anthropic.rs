//! Claude, through Anthropic's Messages API.

use std::path::PathBuf;
use std::sync::Arc;

use beerminal_core::diagnosis::Diagnosis;
use beerminal_core::ports::{AiError, AiProvider, AiRequest, SecretStore};
use serde_json::{json, Value};

use crate::http::{post_json, status_error};
use crate::reply::diagnosis_from_text;
use crate::sign_in::ant;

const DEFAULT_ENDPOINT: &str = "https://api.anthropic.com";
const DEFAULT_MODEL: &str = "claude-opus-5-5";
const API_VERSION: &str = "2026-10-21";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// The account under which the API key is stored.
const KEY_ACCOUNT: &str = "anthropic";
const MAX_TOKENS: u32 = 16_000;

/// Models that accept server-side fallbacks: if a safety classifier declines
/// the request, the API re-runs it on the model Anthropic recommends.
const MODELS_WITH_FALLBACK: &[&str] = &[
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-5",
    "claude-fable-5-2",
    "claude-fable-5-1",
];

pub(crate) struct Anthropic {
    model: String,
    endpoint: String,
    secrets: Arc<dyn SecretStore>,
    /// Anthropic's `ant` command, whose Console sign-in is used when the
    /// Keychain has no key.
    ant: Option<PathBuf>,
}

impl Anthropic {
    pub(crate) fn new(
        model: Option<String>,
        endpoint: Option<String>,
        secrets: Arc<dyn SecretStore>,
        ant: Option<PathBuf>,
    ) -> Self {
        Self {
            model: model.unwrap_or_else(|| DEFAULT_MODEL.to_owned()),
            endpoint: endpoint.unwrap_or_else(|| DEFAULT_ENDPOINT.to_owned()),
            secrets,
            ant,
        }
    }

    /// The header that authenticates a request: the Keychain's API key, or
    /// else a token of the Console sign-in.
    fn credential(&self) -> Result<(&'static str, String), AiError> {
        if let Some(key) = self.secrets.secret(KEY_ACCOUNT) {
            return Ok(("x-api-key", key));
        }
        let program = self.ant.as_deref().ok_or_else(|| {
            AiError::NotConfigured(
                "no hay clave de API de Anthropic en el llavero ni sesión de Console".to_owned(),
            )
        })?;
        Ok(("authorization", format!("Bearer {}", ant::access_token(program)?)))
    }

    fn request_body(&self, request: &AiRequest) -> Value {
        let mut body = json!({
            "model": self.model,
            "max_tokens": MAX_TOKENS,
            "system": request.system,
            "messages": [{"role": "user", "content": request.message}],
            // The answer must be exactly the object the terminal can act on.
            "output_config": {
                "effort": "medium",
                "format": {"type": "json_schema", "schema": reply_schema()},
            },
        });
        if self.uses_fallback() {
            body["fallbacks"] = json!("default");
        }
        body
    }

    fn uses_fallback(&self) -> bool {
        MODELS_WITH_FALLBACK.contains(&self.model.as_str())
    }
}

impl AiProvider for Anthropic {
    fn label(&self) -> String {
        format!("Anthropic ({})", self.model)
    }

    fn diagnose(&self, request: &AiRequest) -> Result<Diagnosis, AiError> {
        let mut headers = vec![self.credential()?, ("anthropic-version", API_VERSION.to_owned())];
        if self.uses_fallback() {
            headers.push(("anthropic-beta", FALLBACK_BETA.to_owned()));
        }
        let url = format!("{}/v1/messages", self.endpoint);
        let response = post_json(&url, &headers, &self.request_body(request))?;
        if response.status != 200 {
            return Err(status_error(&response));
        }
        diagnosis_from_text(&answer_text(&response.body)?)
    }
}

/// The text of a successful response, after checking why the model stopped.
fn answer_text(body: &Value) -> Result<String, AiError> {
    match body["stop_reason"].as_str() {
        Some("refusal") => {
            let reason = body["stop_details"]["explanation"]
                .as_str()
                .or_else(|| body["stop_details"]["category"].as_str())
                .unwrap_or("sin detalles");
            return Err(AiError::Refused(reason.to_owned()));
        }
        Some("max_tokens") => {
            return Err(AiError::InvalidReply("the answer was cut short".to_owned()))
        }
        _ => {}
    }
    body["content"]
        .as_array()
        .and_then(|blocks| blocks.iter().find(|block| block["type"] == "text"))
        .and_then(|block| block["text"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| AiError::InvalidReply("it has no text".to_owned()))
}

/// The shape the answer must have. Every field is required; unused ones are empty.
fn reply_schema() -> Value {
    let text = json!({"type": "string"});
    json!({
        "type": "object",
        "properties": {
            "explanation": text,
            "action": {"type": "string", "enum": ["none", "command", "patch"]},
            "command": text,
            "path": text,
            "find": text,
            "replace": text,
        },
        "required": ["explanation", "action", "command", "path", "find", "replace"],
        "additionalProperties": false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{serve_once, FixedSecrets};
    use beerminal_core::diagnosis::ProposedAction;

    fn request() -> AiRequest {
        AiRequest {
            system: "instrucciones".to_owned(),
            message: "<command>\ngit psuh\n</command>".to_owned(),
        }
    }

    fn provider(endpoint: String, model: Option<&str>, key: Option<&str>) -> Anthropic {
        Anthropic::new(
            model.map(str::to_owned),
            Some(endpoint),
            Arc::new(FixedSecrets(key.map(str::to_owned))),
            None,
        )
    }

    #[test]
    fn the_request_follows_the_messages_api_and_the_answer_is_read() {
        let reply = json!({
            "stop_reason": "end_turn",
            "content": [
                {"type": "thinking", "thinking": ""},
                {"type": "text", "text": "{\"explanation\":\"Errata en push.\",\"action\":\"command\",\"command\":\"git push\",\"path\":\"\",\"find\":\"\",\"replace\":\"\"}"}
            ]
        });
        let (endpoint, received) = serve_once(200, &reply.to_string());
        let diagnosis =
            provider(endpoint, None, Some("clave-de-prueba")).diagnose(&request()).unwrap();
        assert_eq!(diagnosis.action, Some(ProposedAction::Command("git push".to_owned())));

        let received = received.recv().unwrap();
        assert!(received.head.starts_with("POST /v1/messages "), "{}", received.head);
        let header = |name: &str| received.header(name);
        assert_eq!(header("x-api-key").as_deref(), Some("clave-de-prueba"));
        assert_eq!(header("anthropic-version").as_deref(), Some(API_VERSION));
        assert_eq!(header("anthropic-beta").as_deref(), Some(FALLBACK_BETA));
        let body: Value = serde_json::from_str(&received.body).unwrap();
        assert_eq!(body["model"], DEFAULT_MODEL);
        assert_eq!(body["system"], "instrucciones");
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["fallbacks"], "default");
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");
        assert_eq!(body["output_config"]["format"]["schema"]["additionalProperties"], false);
        assert!(body.get("thinking").is_none() && body.get("temperature").is_none());
    }

    #[test]
    fn models_without_server_side_fallback_do_not_ask_for_it() {
        let reply = json!({"stop_reason": "end_turn", "content": [{"type": "text", "text": "{\"explanation\":\"x\",\"action\":\"none\"}"}]});
        let (endpoint, received) = serve_once(200, &reply.to_string());
        provider(endpoint, Some("claude-haiku-5-5"), Some("k")).diagnose(&request()).unwrap();
        let received = received.recv().unwrap();
        assert_eq!(received.header("anthropic-beta"), None);
        let body: Value = serde_json::from_str(&received.body).unwrap();
        assert!(body.get("fallbacks").is_none());
        assert_eq!(body["model"], "claude-haiku-5-5");
    }

    #[test]
    fn refusals_truncations_and_errors_are_reported_as_such() {
        let refusal = json!({"stop_reason": "refusal", "stop_details": {"type": "refusal", "category": "cyber"}, "content": []});
        let (endpoint, _received) = serve_once(200, &refusal.to_string());
        assert_eq!(
            provider(endpoint, None, Some("k")).diagnose(&request()),
            Err(AiError::Refused("cyber".to_owned()))
        );

        let truncated =
            json!({"stop_reason": "max_tokens", "content": [{"type": "text", "text": "{\"expl"}]});
        let (endpoint, _received) = serve_once(200, &truncated.to_string());
        assert!(matches!(
            provider(endpoint, None, Some("k")).diagnose(&request()),
            Err(AiError::InvalidReply(_))
        ));

        let unauthorized = json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}});
        let (endpoint, _received) = serve_once(401, &unauthorized.to_string());
        let error = provider(endpoint, None, Some("mala")).diagnose(&request()).unwrap_err();
        assert!(
            matches!(&error, AiError::NotConfigured(text) if text.contains("invalid x-api-key")),
            "{error:?}"
        );
    }

    #[test]
    fn without_a_key_nothing_is_sent() {
        let error =
            provider("http://127.0.0.1:1".to_owned(), None, None).diagnose(&request()).unwrap_err();
        assert!(matches!(error, AiError::NotConfigured(_)));
    }
}
