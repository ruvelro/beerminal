//! The pieces of the OAuth exchange with OpenAI that hold no state: what
//! its answers mean and which of its addresses can be trusted.

use std::time::{SystemTime, UNIX_EPOCH};

use beerminal_core::ports::AiError;
use serde_json::Value;

use super::credentials::Record;
use super::{DISCOVERY_URL, ISSUER, REGISTRATION_CLIENT};
use crate::http::{get_json, post_form, status_error, Response};

/// The client id after the callback: the one registered now, or the one
/// registered before, never two different ones.
pub(super) fn issued_client(
    saved: Option<&str>,
    returned: Option<&str>,
) -> Result<String, AiError> {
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
pub(super) fn apply_tokens(record: &mut Record, body: &Value) {
    record.access_token = body["access_token"].as_str().map(str::to_owned);
    if let Some(refresh) = body["refresh_token"].as_str() {
        record.refresh_token = Some(refresh.to_owned());
    }
    record.expires_at = now() + body["expires_in"].as_u64().unwrap_or(0);
    if let Some(scopes) = body["scope"].as_str() {
        record.scopes = scopes.to_owned();
    }
}

/// OpenAI's OpenID configuration: issuer, keys and revocation endpoint.
pub(super) fn discovery() -> Result<Value, AiError> {
    let response = get_json(DISCOVERY_URL, &[])?;
    match response.status {
        200 => Ok(response.body),
        _ => Err(status_error(&response)),
    }
}

/// The address `name` of the OpenID configuration, only if it is one of
/// the issuer's own over HTTPS: keys and tokens go nowhere else, whatever
/// the document says.
pub(super) fn issuer_endpoint<'a>(discovery: &'a Value, name: &str) -> Result<&'a str, AiError> {
    discovery[name].as_str().filter(|address| is_issuer_address(address)).ok_or_else(|| {
        AiError::InvalidReply(format!("la configuración de ChatGPT no trae un {name} válido"))
    })
}

pub(super) fn is_issuer_address(address: &str) -> bool {
    address.strip_prefix(ISSUER).is_some_and(|rest| rest.starts_with('/'))
}

/// Asks OpenAI to revoke the refresh token; whether it confirmed.
pub(super) fn revoke(token: &str, client_id: &str) -> bool {
    let Ok(discovery) = discovery() else { return false };
    let Ok(endpoint) = issuer_endpoint(&discovery, "revocation_endpoint") else { return false };
    let fields = [("token", token), ("token_type_hint", "refresh_token"), ("client_id", client_id)];
    post_form(endpoint, &fields).is_ok_and(|response| response.status == 200)
}

pub(super) fn oauth_code(body: &Value) -> &str {
    body["error"].as_str().or_else(|| body["error"]["code"].as_str()).unwrap_or_default()
}

pub(super) fn oauth_error(response: &Response) -> AiError {
    let code = oauth_code(&response.body);
    let description = response.body["error_description"].as_str().unwrap_or(code);
    match code {
        "" => status_error(response),
        _ => AiError::NotConfigured(format!("ChatGPT: {description}")),
    }
}

pub(super) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}
