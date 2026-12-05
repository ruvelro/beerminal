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
/// The page the browser shows once it has handed over the answer. Whether
/// the sign-in worked is only known later, so it points back to Beerminal.
const DONE_PAGE: &str = "<h1>🍺 Listo</h1><p>Vuelve a Beerminal: allí verás si se ha completado \
el inicio de sesión. Ya puedes cerrar esta pestaña.</p>";
const CANCELLED_PAGE: &str =
    "<h1>Inicio de sesión cancelado</h1><p>No se ha guardado nada. Ya puedes cerrar esta pestaña.</p>";
/// For an answer that does not belong to the attempt under way, such as a
/// forged link: it is ignored and the attempt keeps waiting.
const FOREIGN_PAGE: &str = "<h1>Respuesta no válida</h1><p>Esta respuesta no corresponde al \
inicio de sesión que Beerminal tiene en curso, así que se ha ignorado.</p>";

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

    /// Waits for the browser to come back to `path` with this attempt's
    /// `state` and returns its query parameters. Other paths (such as a
    /// favicon) get a 404, and answers with another `state` an error page;
    /// both are ignored, so a stray request cannot end the attempt.
    pub(crate) fn wait(
        &self,
        path: &str,
        state: &str,
        timeout: Duration,
    ) -> Result<Vec<(String, String)>, AiError> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(params) = answer(stream, path, state) {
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

/// Reads one request and answers it; returns its parameters if it is the
/// answer to this attempt.
fn answer(stream: TcpStream, path: &str, state: &str) -> Option<Vec<(String, String)>> {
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
    let params = query::decode(query);
    let (status, body, result) = match (param(&params, "state"), param(&params, "error")) {
        (Some(sent), _) if sent != state => ("400 Bad Request", FOREIGN_PAGE, None),
        (None, _) => ("400 Bad Request", FOREIGN_PAGE, None),
        (Some(_), Some(_)) => ("200 OK", CANCELLED_PAGE, Some(params)),
        (Some(_), None) => ("200 OK", DONE_PAGE, Some(params)),
    };
    let page = format!(
        "<!doctype html><meta charset=utf-8><title>Beerminal</title>\
         <body style=\"font:16px -apple-system,sans-serif;margin:3em\">{body}"
    );
    let response = format!(
        "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\n\
         cache-control: no-store\r\nconnection: close\r\n\r\n{page}",
        page.len()
    );
    let _ = stream.write_all(response.as_bytes());
    result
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
            let forged = get(port, "/callback?code=evil&state=other");
            let done = get(port, "/callback?code=abc&state=x%20y");
            (missing, forged, done)
        });
        let params = loopback.wait("/callback", "x y", Duration::from_secs(5)).unwrap();
        assert_eq!(param(&params, "code"), Some("abc"), "the forged answer was skipped");
        let (missing, forged, done) = browser.join().unwrap();
        assert!(missing.starts_with("HTTP/1.1 404"));
        assert!(forged.starts_with("HTTP/1.1 400") && !forged.contains("Listo"));
        assert!(done.contains("Listo") && done.contains("Vuelve a Beerminal"));
    }

    #[test]
    fn a_cancelled_sign_in_does_not_say_it_is_done() {
        let loopback = Loopback::bind().unwrap();
        let port = loopback.port().unwrap();
        let browser =
            std::thread::spawn(move || get(port, "/callback?error=access_denied&state=s"));
        let params = loopback.wait("/callback", "s", Duration::from_secs(5)).unwrap();
        assert_eq!(param(&params, "error"), Some("access_denied"));
        let page = browser.join().unwrap();
        assert!(page.contains("cancelado") && !page.contains("Listo"));
    }

    #[test]
    fn waiting_ends() {
        let loopback = Loopback::bind().unwrap();
        assert!(loopback.wait("/callback", "s", Duration::from_millis(300)).is_err());
    }
}
