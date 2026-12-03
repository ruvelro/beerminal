//! Signing in to providers through the browser.

pub(crate) mod ant;
pub(crate) mod loopback;
pub(crate) mod openrouter;
pub(crate) mod pkce;
pub(crate) mod query;

use beerminal_core::links::SafeUrl;
use beerminal_core::ports::{AiError, UrlOpener};

/// Hands a sign-in page to the default browser.
pub(crate) fn open_in_browser(opener: &dyn UrlOpener, url: &str) -> Result<(), AiError> {
    let url = SafeUrl::parse(url).ok_or_else(|| {
        AiError::InvalidReply("la dirección de inicio de sesión no es válida".to_owned())
    })?;
    opener.open(&url);
    Ok(())
}

/// Checks that the browser came back from the attempt that was started,
/// and not from a forged link (`state`), and that the user agreed.
pub(crate) fn checked_callback<'a>(
    params: &'a [(String, String)],
    state: &str,
) -> Result<&'a [(String, String)], AiError> {
    if loopback::param(params, "state") != Some(state) {
        return Err(AiError::Refused(
            "la respuesta del navegador no corresponde a este intento".to_owned(),
        ));
    }
    if let Some(error) = loopback::param(params, "error") {
        let message = match error {
            "access_denied" => "has cancelado el inicio de sesión".to_owned(),
            other => format!("el proveedor no completó el inicio de sesión: {other}"),
        };
        return Err(AiError::Refused(message));
    }
    Ok(params)
}

#[cfg(test)]
pub(crate) mod fake_browser {
    //! An opener that plays the user: it follows the sign-in page straight
    //! back to the callback with a code.

    #![allow(clippy::unwrap_used)]

    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Mutex;

    use beerminal_core::links::SafeUrl;
    use beerminal_core::ports::UrlOpener;

    use super::query;

    /// Answers every sign-in page with `code`, echoing its `state`.
    pub(crate) struct FakeBrowser {
        pub code: &'static str,
        /// The query parameters of the page it was sent to.
        pub opened: Mutex<Vec<(String, String)>>,
        /// Which parameter of the page names the callback.
        pub callback_param: &'static str,
        /// Extra parameters the provider adds to the callback.
        pub extra: &'static str,
    }

    impl UrlOpener for FakeBrowser {
        fn open(&self, url: &SafeUrl) {
            let (_, page_query) = url.as_str().split_once('?').unwrap();
            let params = query::decode(page_query);
            let find = |name: &str| params.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());
            let callback = find(self.callback_param).unwrap();
            let state = find("state").unwrap();
            *self.opened.lock().unwrap() = params;
            let rest = callback.split_once("://").unwrap().1;
            let (host, path) = rest.split_once('/').unwrap();
            let port: u16 = host.rsplit(':').next().unwrap().parse().unwrap();
            let target = format!(
                "/{path}?code={}&{}&{}",
                self.code,
                query::encode(&[("state", &state)]),
                self.extra
            );
            let target = target.trim_end_matches('&').to_owned();
            std::thread::spawn(move || {
                let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                write!(stream, "GET {target} HTTP/1.1\r\nhost: x\r\n\r\n").unwrap();
                let mut reply = String::new();
                let _ = stream.read_to_string(&mut reply);
            });
        }
    }
}
