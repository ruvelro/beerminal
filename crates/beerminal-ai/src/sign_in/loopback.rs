//! The one-shot web server on this machine that receives the browser after
//! the user signs in.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use beerminal_core::ports::AiError;

use super::query;

/// How long the user has to finish in the browser.
pub(crate) const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
/// How often the listener checks for the browser while waiting.
const POLL: Duration = Duration::from_millis(200);
/// How long a connected browser has to send its request.
const READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REQUEST_LINE: u64 = 8 * 1024;
const PAGE: &str = "<!doctype html><meta charset=utf-8><title>Beerminal</title>\
<body style=\"font:16px -apple-system,sans-serif;margin:3em\">\
<h1>🍺 Listo</h1><p>Ya puedes cerrar esta pestaña y volver a Beerminal.</p>";

/// A listener on the loopback interface, on a port the system chose.
pub(crate) struct Loopback {
    listener: TcpListener,
}

impl Loopback {
    /// Starts listening; it must be running before the browser is opened.
    pub(crate) fn bind() -> Result<Self, AiError> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(network)?;
        listener.set_nonblocking(true).map_err(network)?;
        Ok(Self { listener })
    }

    pub(crate) fn port(&self) -> Result<u16, AiError> {
        Ok(self.listener.local_addr().map_err(network)?.port())
    }

    /// Waits for the browser to ask for `path` and returns its query
    /// parameters. Requests for other paths (such as a favicon) are
    /// answered with 404 and ignored.
    pub(crate) fn wait(
        &self,
        path: &str,
        timeout: Duration,
    ) -> Result<Vec<(String, String)>, AiError> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(params) = answer(stream, path) {
                        return Ok(params);
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(POLL);
                }
                Err(error) => return Err(network(error)),
            }
        }
        Err(AiError::NotConfigured("no se terminó el inicio de sesión a tiempo".to_owned()))
    }
}

/// Reads one request and answers it; returns its parameters if it was for `path`.
fn answer(stream: TcpStream, path: &str) -> Option<Vec<(String, String)>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(READ_TIMEOUT)).ok()?;
    let mut line = String::new();
    BufReader::new(std::io::Read::take(&stream, MAX_REQUEST_LINE)).read_line(&mut line).ok()?;
    // "GET /path?query HTTP/1.1"
    let target = line.strip_prefix("GET ")?.split(' ').next()?;
    let (request_path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut stream = stream;
    if request_path != path {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
        return None;
    }
    let response = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\n\
         cache-control: no-store\r\nconnection: close\r\n\r\n{PAGE}",
        PAGE.len()
    );
    let _ = stream.write_all(response.as_bytes());
    Some(query::decode(query))
}

/// The value of parameter `name`, if the browser sent it.
pub(crate) fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
}

fn network(error: std::io::Error) -> AiError {
    AiError::Network(error.to_string())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::io::Read;

    use super::*;

    fn get(port: u16, target: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(format!("GET {target} HTTP/1.1\r\nhost: x\r\n\r\n").as_bytes()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }

    #[test]
    fn the_callback_brings_its_parameters_and_other_paths_are_ignored() {
        let loopback = Loopback::bind().unwrap();
        let port = loopback.port().unwrap();
        let browser = std::thread::spawn(move || {
            let missing = get(port, "/favicon.ico");
            let done = get(port, "/callback?code=abc&state=x%20y");
            (missing, done)
        });
        let params = loopback.wait("/callback", Duration::from_secs(5)).unwrap();
        assert_eq!(param(&params, "code"), Some("abc"));
        assert_eq!(param(&params, "state"), Some("x y"));
        let (missing, done) = browser.join().unwrap();
        assert!(missing.starts_with("HTTP/1.1 404"));
        assert!(done.contains("Listo"));
    }

    #[test]
    fn waiting_ends() {
        let loopback = Loopback::bind().unwrap();
        assert!(loopback.wait("/callback", Duration::from_millis(300)).is_err());
    }
}
