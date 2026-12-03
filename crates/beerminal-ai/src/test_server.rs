//! A one-request HTTP server on localhost, for testing providers offline.

#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{channel, Receiver};

use beerminal_core::ports::SecretStore;

/// What the server received.
pub(crate) struct Received {
    /// The request line and headers.
    pub head: String,
    pub body: String,
}

impl Received {
    /// The value of a header, by case-insensitive name.
    pub(crate) fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim().to_owned())
        })
    }
}

/// Starts a server that answers one request with `status` and `body`.
/// Returns its base URL and a channel that yields what it received.
pub(crate) fn serve_once(status: u16, body: &str) -> (String, Receiver<Received>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let (sender, received) = channel();
    let body = body.to_owned();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let mut head = String::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
            head.push_str(&line);
        }
        let length = head
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .map(|v| v.trim().parse::<usize>().unwrap())
            })
            .unwrap_or(0);
        let mut request_body = vec![0; length];
        reader.read_exact(&mut request_body).unwrap();
        let response = format!(
            "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        reader.get_mut().write_all(response.as_bytes()).unwrap();
        let _ = sender.send(Received { head, body: String::from_utf8(request_body).unwrap() });
    });
    (endpoint, received)
}

/// A secret store with one fixed answer for every account.
pub(crate) struct FixedSecrets(pub Option<String>);

impl SecretStore for FixedSecrets {
    fn secret(&self, _account: &str) -> Option<String> {
        self.0.clone()
    }

    fn store(&self, _account: &str, _secret: &str) -> Result<(), String> {
        Err("read-only".to_owned())
    }
}
