//! Reading the event stream of the Responses API.

use beerminal_core::ports::AiError;
use serde_json::Value;

/// The text the model wrote, once the stream says the response completed.
pub(crate) fn output_text(stream: &str) -> Result<String, AiError> {
    let mut text = String::new();
    for line in stream.lines() {
        let Some(data) = line.strip_prefix("data:").map(str::trim) else { continue };
        let Ok(event) = serde_json::from_str::<Value>(data) else { continue };
        match event["type"].as_str().unwrap_or_default() {
            "response.output_text.delta" => {
                text.push_str(event["delta"].as_str().unwrap_or_default())
            }
            "response.completed" => {
                return match text.is_empty() {
                    true => completed_text(&event["response"]),
                    false => Ok(text),
                }
            }
            "response.failed" => return Err(error_of(&event["response"]["error"])),
            "response.incomplete" => {
                let reason = event["response"]["incomplete_details"]["reason"].as_str();
                return Err(AiError::InvalidReply(format!(
                    "la respuesta quedó incompleta: {}",
                    reason.unwrap_or("sin motivo")
                )));
            }
            "error" => {
                let error = if event["error"].is_object() { &event["error"] } else { &event };
                return Err(error_of(error));
            }
            _ => {}
        }
    }
    Err(AiError::InvalidReply("la respuesta terminó sin completarse".to_owned()))
}

/// The piece of text a line of the stream adds, if it is a text delta.
pub(crate) fn text_delta(line: &str) -> Option<String> {
    let data = line.strip_prefix("data:")?.trim();
    let event = serde_json::from_str::<Value>(data).ok()?;
    (event["type"] == "response.output_text.delta")
        .then(|| event["delta"].as_str().map(str::to_owned))
        .flatten()
}

/// The text of a completed response, for streams that sent no deltas.
fn completed_text(response: &Value) -> Result<String, AiError> {
    let parts = response["output"].as_array().into_iter().flatten();
    let text: String = parts
        .flat_map(|item| item["content"].as_array().into_iter().flatten())
        .filter(|content| content["type"] == "output_text")
        .filter_map(|content| content["text"].as_str())
        .collect();
    match text.is_empty() {
        true => Err(AiError::InvalidReply("it has no text".to_owned())),
        false => Ok(text),
    }
}

/// The error for a Responses error object, with the recovery OpenAI asks for.
pub(crate) fn error_of(error: &Value) -> AiError {
    let code = error["code"].as_str().unwrap_or_default();
    let message = error["message"].as_str().unwrap_or("sin detalles");
    match code {
        "subscription_sharing_usage_limit_exceeded" => AiError::Refused(
            "has llegado al límite de uso de tu plan de ChatGPT en apps; míralo en ChatGPT → \
             Ajustes → Uso"
                .to_owned(),
        ),
        "subscription_sharing_usage_unavailable" => AiError::Network(
            "ChatGPT no pudo comprobar tu uso del plan; prueba de nuevo en un rato".to_owned(),
        ),
        "" => AiError::Network(message.to_owned()),
        code => AiError::Network(format!("{code}: {message}")),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn deltas_make_the_text() {
        let stream = "event: response.created\ndata: {\"type\":\"response.created\"}\n\n\
            data: {\"type\":\"response.output_text.delta\",\"delta\":\"{\\\"a\\\":\"}\n\n\
            data: {\"type\":\"response.output_text.delta\",\"delta\":\"1}\"}\n\n\
            data: {\"type\":\"response.completed\",\"response\":{}}\n\n";
        assert_eq!(output_text(stream).unwrap(), "{\"a\":1}");
    }

    #[test]
    fn only_text_deltas_add_text() {
        let delta = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"ho\"}";
        assert_eq!(text_delta(delta).as_deref(), Some("ho"));
        assert_eq!(text_delta("data: {\"type\":\"response.created\"}"), None);
        assert_eq!(text_delta("event: response.output_text.delta"), None);
        assert_eq!(text_delta("data: [DONE]"), None);
    }

    #[test]
    fn the_final_response_is_read_without_deltas() {
        let stream = "data: {\"type\":\"response.completed\",\"response\":{\"output\":[{\"content\":[{\"type\":\"output_text\",\"text\":\"hola\"}]}]}}\n";
        assert_eq!(output_text(stream).unwrap(), "hola");
    }

    #[test]
    fn usage_limits_and_cut_streams_are_errors() {
        let limited = "data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"subscription_sharing_usage_limit_exceeded\"}}}\n";
        assert!(matches!(output_text(limited), Err(AiError::Refused(_))));
        let cut = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"x\"}\n";
        assert!(matches!(output_text(cut), Err(AiError::InvalidReply(_))));
    }
}
