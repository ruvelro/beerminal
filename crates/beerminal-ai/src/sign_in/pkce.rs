//! Random values for an OAuth attempt: the PKCE pair, `state` and `nonce`.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use beerminal_core::ports::AiError;
use ring::digest::{digest, SHA256};
use ring::rand::{SecureRandom, SystemRandom};

/// Bytes of randomness in every value: 256 bits.
const RANDOM_BYTES: usize = 32;

/// A PKCE verifier and its S256 challenge (RFC 7636).
pub(crate) struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

impl Pkce {
    pub(crate) fn new() -> Result<Self, AiError> {
        let verifier = random_token()?;
        let challenge = Self::challenge_of(&verifier);
        Ok(Self { verifier, challenge })
    }

    /// The S256 challenge of a verifier.
    pub(crate) fn challenge_of(verifier: &str) -> String {
        URL_SAFE_NO_PAD.encode(digest(&SHA256, verifier.as_bytes()))
    }
}

/// A fresh unguessable value, base64url without padding.
pub(crate) fn random_token() -> Result<String, AiError> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes::<RANDOM_BYTES>()?))
}

/// A random UUID (version 4) as a URN, which identifies nothing about the user.
pub(crate) fn random_uuid_urn() -> Result<String, AiError> {
    let mut bytes = random_bytes::<16>()?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!(
        "urn:uuid:{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    ))
}

fn random_bytes<const N: usize>() -> Result<[u8; N], AiError> {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| AiError::NotConfigured("el sistema no dio números aleatorios".to_owned()))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_is_the_rfc_7636_example() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = Pkce::challenge_of(verifier);
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn values_are_long_and_different() {
        let pkce = Pkce::new().unwrap();
        assert_eq!(pkce.verifier.len(), 43);
        assert_ne!(random_token().unwrap(), random_token().unwrap());
    }

    #[test]
    fn uuids_have_the_version_and_variant_bits() {
        let urn = random_uuid_urn().unwrap();
        assert_eq!(urn.len(), "urn:uuid:".len() + 36);
        assert_eq!(&urn[23..24], "4");
        assert!(matches!(&urn[28..29], "8" | "9" | "a" | "b"));
    }
}
