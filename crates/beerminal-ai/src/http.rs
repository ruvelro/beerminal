//! The few HTTP operations the providers and the sign-ins need.

use std::io::{BufRead, BufReader};
use std::sync::OnceLock;
use std::time::Duration;

use beerminal_core::ports::AiError;
use serde_json::Value;
use ureq::http::Response as HttpResponse;
use ureq::Body;

/// Models can take a while; beyond this the request is abandoned.
const TIMEOUT: Duration = Duration::from_secs(120);
/// No answer the providers give is anywhere near this size.
const MAX_BODY: u64 = 10 * 1024 * 1024;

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
    text_of(json_request(url, headers).send(body.to_string()))
}

/// Like [`post_json_text`], calling `on_line` with each line of a
/// successful answer as it arrives, for streams of events.
pub(crate) fn post_json_stream(
    url: &str,
    headers: &[(&str, String)],
    body: &Value,
    on_line: &mut dyn FnMut(&str),
) -> Result<TextResponse, AiError> {
    let mut response = json_request(url, headers).send(body.to_string()).map_err(network)?;
    let status = response.status().as_u16();
    let reader = BufReader::new(response.body_mut().with_config().limit(MAX_BODY).reader());
    let mut text = String::new();
    for line in reader.lines() {
        let line = line.map_err(network)?;
        if status == 200 {
            on_line(&line);
        }
        text.push_str(&line);
        text.push('\n');
    }
    Ok(TextResponse { status, text })
}

fn json_request(
    url: &str,
    headers: &[(&str, String)],
) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
    let mut request = agent().post(url).header("content-type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, value.as_str());
    }
    request
}

/// Sends a form (`application/x-www-form-urlencoded`), as OAuth servers expect.
pub(crate) fn post_form(url: &str, fields: &[(&str, &str)]) -> Result<Response, AiError> {
    let response = text_of(agent().post(url).send_form(fields.iter().copied()))?;
    // A revocation answers with an empty body.
    if response.text.trim().is_empty() {
        return Ok(Response { status: response.status, body: Value::Null });
    }
    parsed(response)
}

/// Fetches JSON from `url`.
pub(crate) fn get_json(url: &str, headers: &[(&str, String)]) -> Result<Response, AiError> {
    let mut request = agent().get(url);
    for (name, value) in headers {
        request = request.header(*name, value.as_str());
    }
    parsed(text_of(request.call())?)
}

/// One client for every request, so that a connection already open to a
/// service is used again instead of negotiating a new one each time.
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            // Error statuses carry a JSON explanation that is worth reading.
            .http_status_as_error(false)
            .timeout_global(Some(TIMEOUT))
            // Keys and tokens travel in headers: they go to the address that
            // was configured and nowhere a server may point to. A redirect
            // comes back as its own status, which is then reported.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .build()
            .into()
    })
}

fn network(error: impl std::fmt::Display) -> AiError {
    AiError::Network(error.to_string())
}

fn text_of(sent: Result<HttpResponse<Body>, ureq::Error>) -> Result<TextResponse, AiError> {
    let mut response = sent.map_err(network)?;
    let status = response.status().as_u16();
    let text =
        response.body_mut().with_config().limit(MAX_BODY).read_to_string().map_err(network)?;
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::test_server::serve_once;
    use serde_json::json;

    #[test]
    fn a_stream_is_read_line_by_line_and_kept_whole() {
        let (endpoint, _received) = serve_once(200, "data: uno\n\ndata: dos\n");
        let mut lines = Vec::new();
        let response =
            post_json_stream(&endpoint, &[], &json!({}), &mut |line| lines.push(line.to_owned()))
                .unwrap();
        assert_eq!(lines, ["data: uno", "", "data: dos"]);
        assert_eq!(response.status, 200);
        assert_eq!(response.text, "data: uno\n\ndata: dos\n");
    }

    #[test]
    fn an_error_answer_is_not_streamed() {
        let (endpoint, _received) = serve_once(400, "{\"error\":{\"message\":\"no\"}}");
        let mut lines = 0;
        let response = post_json_stream(&endpoint, &[], &json!({}), &mut |_| lines += 1).unwrap();
        assert_eq!((lines, response.status), (0, 400));
        assert_eq!(response.json().body["error"]["message"], "no");
    }

    #[test]
    fn a_redirect_is_reported_and_never_followed() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let elsewhere = TcpListener::bind("127.0.0.1:0").unwrap();
        elsewhere.set_nonblocking(true).unwrap();
        let target = format!("http://{}/v1", elsewhere.local_addr().unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 2048];
            let _ = stream.read(&mut request).unwrap();
            let answer = format!(
                "HTTP/1.1 307 X\r\nlocation: {target}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            );
            stream.write_all(answer.as_bytes()).unwrap();
        });

        let headers = [("x-api-key", "secreta".to_owned())];
        let response = post_json_text(&endpoint, &headers, &json!({})).unwrap();
        assert_eq!(response.status, 307);
        assert!(elsewhere.accept().is_err(), "the key must not travel to another address");
    }
}
