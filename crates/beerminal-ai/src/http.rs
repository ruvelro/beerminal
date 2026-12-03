//! The few HTTP operations the providers and the sign-ins need.

use std::time::Duration;

use beerminal_core::ports::AiError;
use serde_json::Value;
use ureq::http::Response as HttpResponse;
use ureq::Body;

/// Models can take a while; beyond this the request is abandoned.
const TIMEOUT: Duration = Duration::from_secs(120);

/// A response: its status code and its body parsed as JSON.
pub(crate) struct Response {
    pub status: u16,
    pub body: Value,
}

/// A response whose body is kept as text, such as a stream of events.
pub(crate) struct TextResponse {
    pub status: u16,
    pub text: String,
}

impl TextResponse {
    /// The body as JSON, for error statuses.
    pub(crate) fn json(&self) -> Response {
        let body = serde_json::from_str(&self.text).unwrap_or(Value::Null);
        Response { status: self.status, body }
    }
}

/// Sends `body` as JSON to `url` with the given headers.
pub(crate) fn post_json(
    url: &str,
    headers: &[(&str, String)],
    body: &Value,
) -> Result<Response, AiError> {
    parsed(post_json_text(url, headers, body)?)
}

/// Like [`post_json`], but keeps the answer as text.
pub(crate) fn post_json_text(
    url: &str,
    headers: &[(&str, String)],
    body: &Value,
) -> Result<TextResponse, AiError> {
    let mut request = ureq::post(url)
        .config()
        // Error statuses carry a JSON explanation that is worth reading.
        .http_status_as_error(false)
        .timeout_global(Some(TIMEOUT))
        .build()
        .header("content-type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, value.as_str());
    }
    text_of(request.send(body.to_string()))
}

/// Sends a form (`application/x-www-form-urlencoded`), as OAuth servers expect.
pub(crate) fn post_form(url: &str, fields: &[(&str, &str)]) -> Result<Response, AiError> {
    let request =
        ureq::post(url).config().http_status_as_error(false).timeout_global(Some(TIMEOUT)).build();
    let response = text_of(request.send_form(fields.iter().copied()))?;
    // A revocation answers with an empty body.
    if response.text.trim().is_empty() {
        return Ok(Response { status: response.status, body: Value::Null });
    }
    parsed(response)
}

/// Fetches JSON from `url`.
pub(crate) fn get_json(url: &str, headers: &[(&str, String)]) -> Result<Response, AiError> {
    let mut request =
        ureq::get(url).config().http_status_as_error(false).timeout_global(Some(TIMEOUT)).build();
    for (name, value) in headers {
        request = request.header(*name, value.as_str());
    }
    parsed(text_of(request.call())?)
}

fn text_of(sent: Result<HttpResponse<Body>, ureq::Error>) -> Result<TextResponse, AiError> {
    let mut response = sent.map_err(|error| AiError::Network(error.to_string()))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|error| AiError::Network(error.to_string()))?;
    Ok(TextResponse { status, text })
}

fn parsed(response: TextResponse) -> Result<Response, AiError> {
    let body = serde_json::from_str(&response.text)
        .map_err(|_| AiError::InvalidReply(format!("HTTP {}, not JSON", response.status)))?;
    Ok(Response { status: response.status, body })
}

/// The error for a response with a failure status, using the provider's own
/// message when it gives one.
pub(crate) fn status_error(response: &Response) -> AiError {
    let message = response.body["error"]["message"]
        .as_str()
        .or_else(|| response.body["error"].as_str())
        .or_else(|| response.body["detail"].as_str())
        .unwrap_or("no details given");
    let text = format!("HTTP {}: {message}", response.status);
    match response.status {
        401 | 403 => AiError::NotConfigured(text),
        _ => AiError::Network(text),
    }
}
