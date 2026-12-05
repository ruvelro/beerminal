//! OpenRouter's PKCE sign-in, which gives the user's own API key.
//! <https://openrouter.ai/docs/use-cases/oauth-pkce>

use beerminal_core::ports::{AiError, SecretStore, UrlOpener};
use serde_json::json;

use super::loopback::{param, Loopback, SIGN_IN_TIMEOUT};
use super::pkce::{random_token, Pkce};
use super::{checked_callback, open_in_browser, query};
use crate::http::{post_json, status_error};

const AUTH_URL: &str = "https://openrouter.ai/auth";
const KEYS_URL: &str = "https://openrouter.ai/api/v1/auth/keys";
const KEY_ACCOUNT: &str = "openrouter";
const CALLBACK_PATH: &str = "/callback";

/// Where the sign-in happens; other values only in tests.
pub(crate) struct OpenRouterSignIn {
    pub auth_url: String,
    pub keys_url: String,
}

impl Default for OpenRouterSignIn {
    fn default() -> Self {
        Self { auth_url: AUTH_URL.to_owned(), keys_url: KEYS_URL.to_owned() }
    }
}

impl OpenRouterSignIn {
    /// Opens OpenRouter's page, waits for the user to approve, and stores
    /// the key it issues in the Keychain.
    pub(crate) fn run(
        &self,
        opener: &dyn UrlOpener,
        secrets: &dyn SecretStore,
    ) -> Result<String, AiError> {
        let pkce = Pkce::new()?;
        let state = random_token()?;
        let loopback = Loopback::bind()?;
        // OpenRouter accepts any port on localhost.
        let callback = format!("http://localhost:{}{CALLBACK_PATH}", loopback.port()?);
        let page = format!(
            "{}?{}",
            self.auth_url,
            query::encode(&[
                ("callback_url", &callback),
                ("code_challenge", &pkce.challenge),
                ("code_challenge_method", "S256"),
                ("state", &state),
                ("key_label", "Beerminal"),
            ])
        );
        open_in_browser(opener, &page)?;
        let params = loopback.wait(CALLBACK_PATH, &state, SIGN_IN_TIMEOUT)?;
        let code = param(checked_callback(&params, &state)?, "code")
            .ok_or_else(|| AiError::InvalidReply("OpenRouter no devolvió un código".to_owned()))?;
        let body = json!({
            "code": code,
            "code_verifier": pkce.verifier,
            "code_challenge_method": "S256",
        });
        let response = post_json(&self.keys_url, &[], &body)?;
        if response.status != 200 {
            return Err(status_error(&response));
        }
        let key = response.body["key"]
            .as_str()
            .ok_or_else(|| AiError::InvalidReply("OpenRouter no devolvió una clave".to_owned()))?;
        secrets.store(KEY_ACCOUNT, key).map_err(AiError::NotConfigured)?;
        Ok("Conectado con OpenRouter: la clave está en el llavero de macOS".to_owned())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Mutex;

    use super::*;
    use crate::sign_in::fake_browser::FakeBrowser;
    use crate::test_server::serve_once;

    struct Remembering(Mutex<Option<(String, String)>>);

    impl SecretStore for Remembering {
        fn secret(&self, _account: &str) -> Option<String> {
            None
        }

        fn store(&self, account: &str, secret: &str) -> Result<(), String> {
            *self.0.lock().unwrap() = Some((account.to_owned(), secret.to_owned()));
            Ok(())
        }
    }

    #[test]
    fn the_issued_key_ends_up_in_the_keychain() {
        let (server, received) = serve_once(200, r#"{"key":"sk-or-v1-abc"}"#);
        let sign_in = OpenRouterSignIn {
            auth_url: "https://openrouter.ai/auth".to_owned(),
            keys_url: format!("{server}/api/v1/auth/keys"),
        };
        let browser = FakeBrowser {
            code: "the-code",
            opened: Mutex::new(Vec::new()),
            callback_param: "callback_url",
            extra: "",
        };
        let secrets = Remembering(Mutex::new(None));
        sign_in.run(&browser, &secrets).unwrap();
        assert_eq!(
            secrets.0.lock().unwrap().clone(),
            Some(("openrouter".to_owned(), "sk-or-v1-abc".to_owned()))
        );
        let body: serde_json::Value = serde_json::from_str(&received.recv().unwrap().body).unwrap();
        assert_eq!(body["code"], "the-code");
        let opened = browser.opened.lock().unwrap().clone();
        let challenge = opened.iter().find(|(k, _)| k == "code_challenge").unwrap().1.clone();
        let verifier = body["code_verifier"].as_str().unwrap();
        assert_eq!(Pkce::challenge_of(verifier), challenge, "the verifier matches the challenge");
    }
}
