//! The user's ChatGPT plan, through "Sign in with ChatGPT" for open-source
//! local apps and the public Responses API.
//! <https://developers.openai.com/siwc/token-sharing-open-source>

mod credentials;
mod id_token;
mod stream;

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use beerminal_core::diagnosis::Diagnosis;
use beerminal_core::ports::{AiError, AiProvider, AiRequest, UrlOpener};
use serde_json::{json, Value};

pub(crate) use credentials::CredentialFile;
use credentials::Record;

use crate::http::{get_json, post_form, post_json_stream, status_error, Response, TextResponse};
use crate::reply::diagnosis_from_text;
use crate::sign_in::loopback::{param, Loopback, SIGN_IN_TIMEOUT};
use crate::sign_in::pkce::{random_token, random_uuid_urn, Pkce};
use crate::sign_in::{checked_callback, open_in_browser, query};

const AUTHORIZE_URL: &str = "https://auth.openai.com/api/accounts/authorize";
const TOKEN_URL: &str = "https://auth.openai.com/api/accounts/oauth/token";
const DISCOVERY_URL: &str = "https://auth.openai.com/.well-known/openid-configuration";
const ISSUER: &str = "https://auth.openai.com";
const API_URL: &str = "https://api.openai.com/v1";
/// The client id that asks OpenAI to register a new client.
const REGISTRATION_CLIENT: &str = "dynamic_agent_client";
const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const CALLBACK_PATH: &str = "/auth/callback";
/// How much the model reasons before answering.
const REASONING_EFFORT: &str = "low";
/// Renew the access token this long before it expires.
const REFRESH_MARGIN_SECS: u64 = 60;
/// Refresh errors after which only a new sign-in helps.
const DEAD_REFRESH: &[&str] = &[
    "invalid_grant",
    "invalid_refresh_token",
    "token_expired",
    "refresh_token_expired",
    "refresh_token_invalidated",
    "refresh_token_reused",
];

/// The sign-in shared by the provider and the settings panel. The lock
/// keeps two refreshes from racing for the same rotating token.
pub(crate) struct ChatGpt {
    file: CredentialFile,
    lock: Mutex<()>,
    /// The model picked from the account's list, when none is configured.
    listed_model: Mutex<Option<String>>,
}

impl ChatGpt {
    pub(crate) fn new(file: CredentialFile) -> Self {
        Self { file, lock: Mutex::new(()), listed_model: Mutex::new(None) }
    }

    fn locked(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What the settings panel says about the sign-in.
    pub(crate) fn status(&self) -> String {
        match self.file.load() {
            Some(record) if record.signed_in() && !record.may_use_plan() => {
                "sesión sin permiso para usar el plan".to_owned()
            }
            Some(record) if record.signed_in() => {
                let who = record.email.as_deref().unwrap_or("tu cuenta");
                format!("sesión: {who}")
            }
            _ => "sin sesión (Continue with ChatGPT)".to_owned(),
        }
    }

    /// Registers Beerminal if needed and signs in through the browser.
    pub(crate) fn sign_in(&self, opener: &dyn UrlOpener) -> Result<String, AiError> {
        let mut record = match self.file.load() {
            Some(record) => record,
            None => Record { host_id: random_uuid_urn()?, ..Record::default() },
        };
        let pkce = Pkce::new()?;
        let (state, nonce) = (random_token()?, random_token()?);
        let loopback = Loopback::bind()?;
        // Only the port may change between sign-ins, and it must be 127.0.0.1.
        let redirect = format!("http://127.0.0.1:{}{CALLBACK_PATH}", loopback.port()?);
        let client = record.client_id.clone().unwrap_or_else(|| REGISTRATION_CLIENT.to_owned());
        let mut params = vec![
            ("client_id", client.as_str()),
            ("ext_agent_host_id", record.host_id.as_str()),
            ("response_type", "code"),
            ("redirect_uri", redirect.as_str()),
            ("scope", SCOPES),
            ("resource", API_URL),
            ("state", state.as_str()),
            ("nonce", nonce.as_str()),
            ("code_challenge_method", "S256"),
            ("code_challenge", pkce.challenge.as_str()),
        ];
        // The e-mail rather than the ID token suggests the same account: the
        // token would make the address too long to hand to the browser.
        match (&record.client_id, &record.email) {
            (None, _) => params.push(("agent_name_hint", "Beerminal")),
            (Some(_), Some(email)) => params.push(("login_hint", email.as_str())),
            (Some(_), None) => {}
        }
        open_in_browser(opener, &format!("{AUTHORIZE_URL}?{}", query::encode(&params)))?;
        let callback = loopback.wait(CALLBACK_PATH, &state, SIGN_IN_TIMEOUT)?;
        let callback = checked_callback(&callback, &state)?;
        let code = param(callback, "code")
            .ok_or_else(|| AiError::InvalidReply("ChatGPT no devolvió un código".to_owned()))?;
        let client_id = issued_client(record.client_id.as_deref(), param(callback, "client_id"))?;

        let response = post_form(
            TOKEN_URL,
            &[
                ("grant_type", "authorization_code"),
                ("client_id", &client_id),
                ("code", code),
                ("code_verifier", &pkce.verifier),
                ("redirect_uri", &redirect),
                ("resource", API_URL),
            ],
        )?;
        if response.status != 200 {
            return Err(oauth_error(&response));
        }
        let id_token = response.body["id_token"]
            .as_str()
            .ok_or_else(|| AiError::InvalidReply("ChatGPT no devolvió un ID token".to_owned()))?;
        let discovery = discovery()?;
        let keys = get_json(issuer_endpoint(&discovery, "jwks_uri")?, &[])?;
        // The issuer is the one this program knows, not the one the document names.
        let expected =
            id_token::Expected { issuer: ISSUER, client_id: &client_id, nonce: &nonce, now: now() };
        let identity = id_token::validate(id_token, &keys.body, &expected)?;

        let _guard = self.locked();
        if record.subject.as_deref().is_some_and(|subject| subject != identity.subject) {
            // Another account: its registration is separate.
            record.forget_account();
        }
        record.client_id = Some(client_id);
        record.subject = Some(identity.subject);
        record.email = identity.email;
        record.id_token = Some(id_token.to_owned());
        apply_tokens(&mut record, &response.body);
        self.file.save(&record)?;
        if !record.may_use_plan() {
            return Err(AiError::NotConfigured(
                "has iniciado sesión, pero no has dado permiso para usar tu plan de ChatGPT; \
                 repítelo y acéptalo, o usa otro proveedor"
                    .to_owned(),
            ));
        }
        let who = record.email.as_deref().unwrap_or("tu cuenta");
        Ok(format!("Sesión de ChatGPT iniciada: {who}"))
    }

    /// Revokes the refresh token and forgets the account.
    pub(crate) fn sign_out(&self) -> Result<String, AiError> {
        let _guard = self.locked();
        let Some(mut record) = self.file.load().filter(Record::signed_in) else {
            return Ok("No había ninguna sesión de ChatGPT".to_owned());
        };
        let revoked = match (&record.refresh_token, &record.client_id) {
            (Some(token), Some(client_id)) => revoke(token, client_id),
            _ => false,
        };
        record.forget_account();
        self.file.save(&record)?;
        Ok(match revoked {
            true => "Sesión de ChatGPT cerrada y revocada".to_owned(),
            false => {
                "Sesión de ChatGPT borrada de este Mac, pero OpenAI no confirmó la revocación; \
                      puedes quitar el acceso en ChatGPT → Ajustes"
                    .to_owned()
            }
        })
    }

    /// A valid access token, renewing it first if it is about to expire.
    fn access_token(&self) -> Result<String, AiError> {
        let _guard = self.locked();
        let not_signed_in =
            || AiError::NotConfigured("inicia sesión con ChatGPT en Ajustes (⌘,)".to_owned());
        let mut record = self.file.load().ok_or_else(not_signed_in)?;
        if !record.signed_in() {
            return Err(not_signed_in());
        }
        if !record.may_use_plan() {
            return Err(AiError::NotConfigured(
                "falta el permiso para usar tu plan de ChatGPT: vuelve a iniciar sesión".to_owned(),
            ));
        }
        if let Some(token) = &record.access_token {
            if record.expires_at > now() + REFRESH_MARGIN_SECS {
                return Ok(token.clone());
            }
        }
        self.refresh(&mut record)?;
        record.access_token.clone().ok_or_else(not_signed_in)
    }

    fn refresh(&self, record: &mut Record) -> Result<(), AiError> {
        let (Some(refresh_token), Some(client_id)) = (&record.refresh_token, &record.client_id)
        else {
            return Err(AiError::NotConfigured("la sesión de ChatGPT ha caducado".to_owned()));
        };
        let response = post_form(
            TOKEN_URL,
            &[
                ("grant_type", "refresh_token"),
                ("client_id", client_id),
                ("refresh_token", refresh_token),
                ("resource", API_URL),
            ],
        )?;
        if response.status == 200 {
            apply_tokens(record, &response.body);
            return self.file.save(record);
        }
        let code = oauth_code(&response.body);
        if DEAD_REFRESH.contains(&code) {
            record.clear_tokens();
            self.file.save(record)?;
            return Err(AiError::NotConfigured(
                "la sesión de ChatGPT ha caducado: vuelve a iniciarla en Ajustes (⌘,)".to_owned(),
            ));
        }
        // A passing failure: the tokens are kept for the next try.
        Err(oauth_error(&response))
    }

    /// The configured model, or the first one the account lists.
    fn model(&self, configured: Option<&str>, token: &str) -> Result<String, AiError> {
        if let Some(model) = configured {
            return Ok(model.to_owned());
        }
        let mut listed =
            self.listed_model.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(model) = listed.as_ref() {
            return Ok(model.clone());
        }
        let response = get_json(&format!("{API_URL}/models"), &bearer(token))?;
        if response.status != 200 {
            return Err(status_error(&response));
        }
        let model = first_listed_model(&response.body).ok_or_else(|| {
            AiError::NotConfigured("tu cuenta no ofrece modelos: elige uno en ai.model".to_owned())
        })?;
        *listed = Some(model.clone());
        Ok(model)
    }
}

/// The provider that answers with the user's ChatGPT plan.
pub(crate) struct ChatGptProvider {
    session: Arc<ChatGpt>,
    model: Option<String>,
}

impl ChatGptProvider {
    pub(crate) fn new(session: Arc<ChatGpt>, model: Option<String>) -> Self {
        Self { session, model }
    }
}

impl AiProvider for ChatGptProvider {
    fn label(&self) -> String {
        format!("ChatGPT ({})", self.model.as_deref().unwrap_or("modelo de tu plan"))
    }

    fn diagnose(&self, request: &AiRequest) -> Result<Diagnosis, AiError> {
        self.diagnose_streaming(request, &mut |_| {})
    }

    fn diagnose_streaming(
        &self,
        request: &AiRequest,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Diagnosis, AiError> {
        let token = self.session.access_token()?;
        let model = self.session.model(self.model.as_deref(), &token)?;
        let mut body = json!({
            "model": model,
            "instructions": request.system,
            "input": [{
                "type": "message",
                "role": "user",
                "content": [{"type": "input_text", "text": request.message}],
            }],
            // Required for plan usage: nothing is kept on OpenAI's side.
            "store": false,
            "stream": true,
            // Explaining a failed command needs little reasoning: measured
            // on real failures, it answers sooner and just as well.
            "reasoning": {"effort": REASONING_EFFORT},
        });
        let mut response = self.send(&token, &body, progress)?;
        if response.status == 400 && mentions_reasoning(&response.json()) {
            // A model chosen in ai.model may not reason at all.
            body.as_object_mut().map(|fields| fields.remove("reasoning"));
            response = self.send(&token, &body, progress)?;
        }
        if response.status != 200 {
            let response = response.json();
            return Err(match response.body["error"].is_object() {
                true => stream::error_of(&response.body["error"]),
                false => status_error(&response),
            });
        }
        diagnosis_from_text(&stream::output_text(&response.text)?)
    }
}

impl ChatGptProvider {
    /// Sends one request, telling `progress` the text written so far.
    fn send(
        &self,
        token: &str,
        body: &Value,
        progress: &mut dyn FnMut(&str),
    ) -> Result<TextResponse, AiError> {
        let mut written = String::new();
        post_json_stream(&format!("{API_URL}/responses"), &bearer(token), body, &mut |line| {
            if let Some(delta) = stream::text_delta(line) {
                written.push_str(&delta);
                progress(&written);
            }
        })
    }
}

/// Whether an error answer is about the `reasoning` parameter.
fn mentions_reasoning(response: &Response) -> bool {
    let error = &response.body["error"];
    error["param"].as_str().is_some_and(|param| param.starts_with("reasoning"))
        || error["message"].as_str().is_some_and(|message| message.contains("reasoning"))
}

/// The client id after the callback: the one registered now, or the one
/// registered before, never two different ones.
fn issued_client(saved: Option<&str>, returned: Option<&str>) -> Result<String, AiError> {
    match (saved, returned) {
        (Some(saved), Some(returned)) if saved != returned => Err(AiError::Refused(
            "ChatGPT devolvió otro registro de la aplicación; inténtalo de nuevo".to_owned(),
        )),
        (_, Some(client)) | (Some(client), None) if client != REGISTRATION_CLIENT => {
            Ok(client.to_owned())
        }
        _ => Err(AiError::InvalidReply("ChatGPT no registró la aplicación".to_owned())),
    }
}

/// Copies a token response into the record. A refresh replaces the access
/// token, expiry, scopes and rotating refresh token together.
fn apply_tokens(record: &mut Record, body: &Value) {
    record.access_token = body["access_token"].as_str().map(str::to_owned);
    if let Some(refresh) = body["refresh_token"].as_str() {
        record.refresh_token = Some(refresh.to_owned());
    }
    record.expires_at = now() + body["expires_in"].as_u64().unwrap_or(0);
    if let Some(scopes) = body["scope"].as_str() {
        record.scopes = scopes.to_owned();
    }
}

fn first_listed_model(body: &Value) -> Option<String> {
    let models = body["models"].as_array()?;
    models
        .iter()
        .filter(|model| model["visibility"].as_str().is_none_or(|visibility| visibility == "list"))
        .find_map(|model| model["slug"].as_str())
        .map(str::to_owned)
}

/// OpenAI's OpenID configuration: issuer, keys and revocation endpoint.
fn discovery() -> Result<Value, AiError> {
    let response = get_json(DISCOVERY_URL, &[])?;
    match response.status {
        200 => Ok(response.body),
        _ => Err(status_error(&response)),
    }
}

/// The address `name` of the OpenID configuration, only if it is one of
/// the issuer's own over HTTPS: keys and tokens go nowhere else, whatever
/// the document says.
fn issuer_endpoint<'a>(discovery: &'a Value, name: &str) -> Result<&'a str, AiError> {
    discovery[name].as_str().filter(|address| is_issuer_address(address)).ok_or_else(|| {
        AiError::InvalidReply(format!("la configuración de ChatGPT no trae un {name} válido"))
    })
}

fn is_issuer_address(address: &str) -> bool {
    address.strip_prefix(ISSUER).is_some_and(|rest| rest.starts_with('/'))
}

/// Asks OpenAI to revoke the refresh token; whether it confirmed.
fn revoke(token: &str, client_id: &str) -> bool {
    let Ok(discovery) = discovery() else { return false };
    let Ok(endpoint) = issuer_endpoint(&discovery, "revocation_endpoint") else { return false };
    let fields = [("token", token), ("token_type_hint", "refresh_token"), ("client_id", client_id)];
    post_form(endpoint, &fields).is_ok_and(|response| response.status == 200)
}

fn bearer(token: &str) -> Vec<(&'static str, String)> {
    vec![("authorization", format!("Bearer {token}"))]
}

fn oauth_code(body: &Value) -> &str {
    body["error"].as_str().or_else(|| body["error"]["code"].as_str()).unwrap_or_default()
}

fn oauth_error(response: &Response) -> AiError {
    let code = oauth_code(&response.body);
    let description = response.body["error_description"].as_str().unwrap_or(code);
    match code {
        "" => status_error(response),
        _ => AiError::NotConfigured(format!("ChatGPT: {description}")),
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::credentials::PLAN_SCOPE;
    use super::*;

    #[test]
    fn an_error_about_reasoning_is_recognised() {
        let about = |body: Value| mentions_reasoning(&Response { status: 400, body });
        assert!(about(json!({"error": {"param": "reasoning.effort", "message": "x"}})));
        assert!(about(json!({"error": {"message": "Unsupported parameter: reasoning"}})));
        assert!(!about(json!({"error": {"message": "Invalid model"}})));
    }

    #[test]
    fn the_registered_client_is_kept() {
        assert_eq!(issued_client(None, Some("oaiapp_1")).unwrap(), "oaiapp_1");
        assert_eq!(issued_client(Some("oaiapp_1"), None).unwrap(), "oaiapp_1");
        assert_eq!(issued_client(Some("oaiapp_1"), Some("oaiapp_1")).unwrap(), "oaiapp_1");
        assert!(issued_client(Some("oaiapp_1"), Some("oaiapp_2")).is_err());
        assert!(issued_client(None, None).is_err());
        assert!(issued_client(None, Some(REGISTRATION_CLIENT)).is_err());
    }

    #[test]
    fn a_refresh_replaces_tokens_and_keeps_the_old_refresh_token_if_none_comes() {
        let mut record = Record { refresh_token: Some("r1".to_owned()), ..Record::default() };
        apply_tokens(&mut record, &json!({"access_token": "a2", "expires_in": 3600}));
        assert_eq!(record.access_token.as_deref(), Some("a2"));
        assert_eq!(record.refresh_token.as_deref(), Some("r1"));
        assert!(record.expires_at > now() + 3000);
        apply_tokens(
            &mut record,
            &json!({"access_token": "a3", "refresh_token": "r2", "scope": PLAN_SCOPE}),
        );
        assert_eq!(record.refresh_token.as_deref(), Some("r2"));
        assert!(record.may_use_plan());
    }

    #[test]
    fn the_first_listed_model_is_used() {
        let body = json!({"models": [{"slug": "hidden", "visibility": "hide"}, {"slug": "gpt-x", "visibility": "list"}]});
        assert_eq!(first_listed_model(&body).as_deref(), Some("gpt-x"));
        assert_eq!(first_listed_model(&json!({"models": []})), None);
    }

    #[test]
    fn without_a_sign_in_the_provider_asks_for_one() {
        let session = Arc::new(ChatGpt::new(CredentialFile::new(None)));
        let provider = ChatGptProvider::new(session.clone(), None);
        let request = AiRequest { system: String::new(), message: String::new() };
        assert!(matches!(provider.diagnose(&request), Err(AiError::NotConfigured(_))));
        assert_eq!(session.status(), "sin sesión (Continue with ChatGPT)");
    }
}
