//! The one HTTP operation the providers need.

use std::time::Duration;

use beerminal_core::ports::AiError;
use serde_json::Value;

/// Models can take a while; beyond this the request is abandoned.
const TIMEOUT: Duration = Duration::from_secs(120);

/// A response: its status code and its body parsed as JSON.
pub(crate) struct Response {
    pub status: u16,
    pub body: Value,
}

/// Sends `body` as JSON to `url` with the given headers.
pub(crate) fn post_json(
    url: &str,
    headers: &[(&str, String)],
    body: &Value,
) -> Result<Response, AiError> {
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
    let mut response =
        request.send(body.to_string()).map_err(|error| AiError::Network(error.to_string()))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|error| AiError::Network(error.to_string()))?;
    let body = serde_json::from_str(&text)
        .map_err(|_| AiError::InvalidReply(format!("HTTP {status}, not JSON")))?;
    Ok(Response { status, body })
}

/// The error for a response with a failure status, using the provider's own
/// message when it gives one.
pub(crate) fn status_error(response: &Response) -> AiError {
    let message = response.body["error"]["message"]
        .as_str()
        .or_else(|| response.body["error"].as_str())
        .unwrap_or("no details given");
    let text = format!("HTTP {}: {message}", response.status);
    match response.status {
        401 | 403 => AiError::NotConfigured(text),
        _ => AiError::Network(text),
    }
}
