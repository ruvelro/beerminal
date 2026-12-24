//! The provider that answers with the user's ChatGPT plan, through the
//! Responses API.

use std::sync::Arc;

use beerminal_core::diagnosis::Diagnosis;
use beerminal_core::ports::{AiError, AiProvider, AiRequest};
use serde_json::{json, Value};

use super::{bearer, stream, ChatGpt, API_URL};
use crate::http::{post_json_stream, status_error, Response, TextResponse};
use crate::reply::diagnosis_from_text;

/// How much the model reasons before answering.
const REASONING_EFFORT: &str = "low";

/// The provider that answers with the user's ChatGPT plan.
pub(crate) struct ChatGptProvider {
    session: Arc<ChatGpt>,
    model: Option<String>,
}

impl ChatGptProvider {
    pub(crate) fn new(session: Arc<ChatGpt>, model: Option<String>) -> Self {
        Self { session, model }
    }
}

impl AiProvider for ChatGptProvider {
    fn label(&self) -> String {
        format!("ChatGPT ({})", self.model.as_deref().unwrap_or("modelo de tu plan"))
    }

    fn diagnose(&self, request: &AiRequest) -> Result<Diagnosis, AiError> {
        self.diagnose_streaming(request, &mut |_| {})
    }

    fn diagnose_streaming(
        &self,
        request: &AiRequest,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Diagnosis, AiError> {
        let token = self.session.access_token()?;
        let model = self.session.model(self.model.as_deref(), &token)?;
        let mut body = json!({
            "model": model,
            "instructions": request.system,
            "input": [{
                "type": "message",
                "role": "user",
                "content": [{"type": "input_text", "text": request.message}],
            }],
            // Required for plan usage: nothing is kept on OpenAI's side.
            "store": false,
            "stream": true,
            // Explaining a failed command needs little reasoning: measured
            // on real failures, it answers sooner and just as well.
            "reasoning": {"effort": REASONING_EFFORT},
        });
        let mut response = self.send(&token, &body, progress)?;
        if response.status == 400 && mentions_reasoning(&response.json()) {
            // A model chosen in ai.model may not reason at all.
            body.as_object_mut().map(|fields| fields.remove("reasoning"));
            response = self.send(&token, &body, progress)?;
        }
        if response.status != 200 {
            let response = response.json();
            return Err(match response.body["error"].is_object() {
                true => stream::error_of(&response.body["error"]),
                false => status_error(&response),
            });
        }
        diagnosis_from_text(&stream::output_text(&response.text)?)
    }
}

impl ChatGptProvider {
    /// Sends one request, telling `progress` the text written so far.
    fn send(
        &self,
        token: &str,
        body: &Value,
        progress: &mut dyn FnMut(&str),
    ) -> Result<TextResponse, AiError> {
        let mut written = String::new();
        post_json_stream(&format!("{API_URL}/responses"), &bearer(token), body, &mut |line| {
            if let Some(delta) = stream::text_delta(line) {
                written.push_str(&delta);
                progress(&written);
            }
        })
    }
}

/// Whether an error answer is about the `reasoning` parameter.
pub(super) fn mentions_reasoning(response: &Response) -> bool {
    let error = &response.body["error"];
    error["param"].as_str().is_some_and(|param| param.starts_with("reasoning"))
        || error["message"].as_str().is_some_and(|message| message.contains("reasoning"))
}
