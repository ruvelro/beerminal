//! Checking the ID token of a ChatGPT sign-in (OpenID Connect Core, 3.1.3.7):
//! its RS256 signature against OpenAI's published keys, and its claims.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use beerminal_core::ports::AiError;
use ring::signature::{RsaPublicKeyComponents, RSA_PKCS1_2048_8192_SHA256};
use serde_json::Value;

/// What the token must say about this attempt.
pub(crate) struct Expected<'a> {
    pub issuer: &'a str,
    pub client_id: &'a str,
    pub nonce: &'a str,
    /// The current time, in seconds since 1970.
    pub now: u64,
}

/// Who signed in.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Identity {
    pub subject: String,
    pub email: Option<String>,
}

/// Checks `token` against the key set `keys` (a JWKS document) and `expected`.
pub(crate) fn validate(
    token: &str,
    keys: &Value,
    expected: &Expected,
) -> Result<Identity, AiError> {
    let mut parts = token.split('.');
    let (Some(header), Some(payload), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid("no tiene forma de JWT"));
    };
    let header = decoded_json(header)?;
    if header["alg"] != "RS256" {
        return Err(invalid("algoritmo de firma no admitido"));
    }
    let key = signing_key(keys, header["kid"].as_str())?;
    let n = decoded(key["n"].as_str().unwrap_or_default())?;
    let e = decoded(key["e"].as_str().unwrap_or_default())?;
    let signed = format!("{}.{}", token.split('.').next().unwrap_or_default(), payload);
    RsaPublicKeyComponents { n, e }
        .verify(&RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), &decoded(signature)?)
        .map_err(|_| invalid("la firma no es válida"))?;
    check_claims(&decoded_json(payload)?, expected)
}

/// The claims checks, apart from the signature.
pub(crate) fn check_claims(claims: &Value, expected: &Expected) -> Result<Identity, AiError> {
    if claims["iss"] != expected.issuer {
        return Err(invalid("lo emite otro servidor"));
    }
    let audience_matches = match &claims["aud"] {
        Value::String(audience) => audience == expected.client_id,
        Value::Array(audiences) => audiences.iter().any(|audience| audience == expected.client_id),
        _ => false,
    };
    if !audience_matches {
        return Err(invalid("es para otra aplicación"));
    }
    if claims["exp"].as_u64().is_none_or(|expires| expires <= expected.now) {
        return Err(invalid("ha caducado"));
    }
    if claims["nonce"] != expected.nonce {
        return Err(invalid("no corresponde a este intento"));
    }
    let subject = claims["sub"].as_str().filter(|subject| !subject.is_empty());
    Ok(Identity {
        subject: subject.ok_or_else(|| invalid("no dice quién eres"))?.to_owned(),
        email: claims["email"].as_str().map(str::to_owned),
    })
}

/// The RSA key the token names, or the only one if it names none.
fn signing_key<'a>(keys: &'a Value, kid: Option<&str>) -> Result<&'a Value, AiError> {
    let keys = keys["keys"].as_array().ok_or_else(|| invalid("no hay claves publicadas"))?;
    let rsa = keys.iter().filter(|key| key["kty"] == "RSA");
    let found = match kid {
        Some(kid) => rsa.into_iter().find(|key| key["kid"] == kid),
        None if keys.len() == 1 => rsa.into_iter().next(),
        None => None,
    };
    found.ok_or_else(|| invalid("la clave de la firma no está publicada"))
}

fn decoded(part: &str) -> Result<Vec<u8>, AiError> {
    URL_SAFE_NO_PAD.decode(part).map_err(|_| invalid("no es base64url"))
}

fn decoded_json(part: &str) -> Result<Value, AiError> {
    serde_json::from_slice(&decoded(part)?).map_err(|_| invalid("no es JSON"))
}

fn invalid(reason: &str) -> AiError {
    AiError::InvalidReply(format!("el ID token de ChatGPT {reason}"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use super::*;

    const EXPECTED: Expected<'static> = Expected {
        issuer: "https://auth.openai.com",
        client_id: "oaiapp_1",
        nonce: "n1",
        now: 1000,
    };

    fn claims() -> Value {
        json!({"iss": "https://auth.openai.com", "aud": ["oaiapp_1"], "exp": 2000, "nonce": "n1",
               "sub": "user-1", "email": "a@b.c"})
    }

    #[test]
    fn good_claims_name_the_user() {
        let identity = check_claims(&claims(), &EXPECTED).unwrap();
        assert_eq!(
            identity,
            Identity { subject: "user-1".to_owned(), email: Some("a@b.c".to_owned()) }
        );
    }

    #[test]
    fn each_wrong_claim_is_rejected() {
        for (name, value) in [
            ("iss", json!("https://evil.example")),
            ("aud", json!("oaiapp_2")),
            ("exp", json!(999)),
            ("nonce", json!("n2")),
            ("sub", json!("")),
        ] {
            let mut claims = claims();
            claims[name] = value;
            assert!(check_claims(&claims, &EXPECTED).is_err(), "{name}");
        }
    }

    #[test]
    fn an_unsigned_or_badly_signed_token_is_rejected() {
        let part = |value: Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let keys = json!({"keys": [{"kty": "RSA", "kid": "k1", "n": "AQAB", "e": "AQAB"}]});
        let none = format!("{}.{}.", part(json!({"alg": "none"})), part(claims()));
        assert!(validate(&none, &keys, &EXPECTED).is_err());
        let forged =
            format!("{}.{}.AAAA", part(json!({"alg": "RS256", "kid": "k1"})), part(claims()));
        assert!(validate(&forged, &keys, &EXPECTED).is_err());
        let unknown =
            format!("{}.{}.AAAA", part(json!({"alg": "RS256", "kid": "k9"})), part(claims()));
        assert!(validate(&unknown, &keys, &EXPECTED).is_err());
    }
}
