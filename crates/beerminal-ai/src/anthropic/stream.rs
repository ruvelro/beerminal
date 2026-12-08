//! Reading the event stream of the Messages API.

use beerminal_core::ports::AiError;
use serde_json::{json, Value};

/// What a stream of the Messages API has said so far.
#[derive(Debug, Default)]
pub(super) struct MessageStream {
    /// The text blocks, joined. After a server-side fallback the fallback
    /// model continues the partial text, so joining them gives the answer.
    text: String,
    stop_reason: Option<String>,
    stop_details: Value,
    error: Option<Value>,
}

impl MessageStream {
    /// Takes one line of the stream. Returns whether it added text.
    pub(super) fn line(&mut self, line: &str) -> bool {
        let Some(data) = line.strip_prefix("data:").map(str::trim) else { return false };
        let Ok(event) = serde_json::from_str::<Value>(data) else { return false };
        match event["type"].as_str().unwrap_or_default() {
            "content_block_delta" if event["delta"]["type"] == "text_delta" => {
                self.text.push_str(event["delta"]["text"].as_str().unwrap_or_default());
                return true;
            }
            "message_delta" => {
                if let Some(reason) = event["delta"]["stop_reason"].as_str() {
                    self.stop_reason = Some(reason.to_owned());
                }
                if !event["delta"]["stop_details"].is_null() {
                    self.stop_details = event["delta"]["stop_details"].clone();
                }
            }
            "error" => self.error = Some(event["error"].clone()),
            _ => {}
        }
        false
    }

    /// The text written so far.
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    /// The finished stream, as the message a non-streaming request returns.
    pub(super) fn message(self) -> Result<Value, AiError> {
        if let Some(error) = self.error {
            let kind = error["type"].as_str().unwrap_or("error");
            let message = error["message"].as_str().unwrap_or("sin detalles");
            return Err(AiError::Network(format!("{kind}: {message}")));
        }
        let Some(stop_reason) = self.stop_reason else {
            return Err(AiError::InvalidReply("la respuesta terminó sin completarse".to_owned()));
        };
        Ok(json!({
            "stop_reason": stop_reason,
            "stop_details": self.stop_details,
            "content": [{"type": "text", "text": self.text}],
        }))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn read(lines: &[&str]) -> (MessageStream, usize) {
        let mut stream = MessageStream::default();
        let added = lines.iter().filter(|line| stream.line(line)).count();
        (stream, added)
    }

    #[test]
    fn text_deltas_make_the_answer_and_thinking_is_skipped() {
        let (stream, added) = read(&[
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"hm"}}"#,
            r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"{\"a\":"}}"#,
            r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"1}"}}"#,
            r#"data: {"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#,
        ]);
        assert_eq!(added, 2);
        let message = stream.message().unwrap();
        assert_eq!(message["stop_reason"], "end_turn");
        assert_eq!(message["content"][0]["text"], "{\"a\":1}");
    }

    #[test]
    fn errors_and_cut_streams_are_not_answers() {
        let (overloaded, _) = read(&[
            r#"data: {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
        ]);
        assert!(
            matches!(overloaded.message(), Err(AiError::Network(text)) if text.contains("Overloaded"))
        );
        let (cut, _) = read(&[
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"{"}}"#,
        ]);
        assert!(matches!(cut.message(), Err(AiError::InvalidReply(_))));
    }
}
