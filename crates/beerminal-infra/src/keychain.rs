//! API keys kept in the macOS Keychain.

use std::process::{Command, Stdio};

use beerminal_core::ports::SecretStore;

const SECURITY_PROGRAM: &str = "/usr/bin/security";
/// The Keychain "service" all of Beerminal's secrets are stored under.
const SERVICE: &str = "beerminal";

/// Reads secrets with the system's `security` tool. Beerminal never writes
/// them: the user adds a key with
/// `security add-generic-password -s beerminal -a <account> -w`.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeychainSecrets;

impl SecretStore for KeychainSecrets {
    fn secret(&self, account: &str) -> Option<String> {
        if !is_account_name(account) {
            return None;
        }
        let output = Command::new(SECURITY_PROGRAM)
            .args(["find-generic-password", "-s", SERVICE, "-a", account, "-w"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let secret = String::from_utf8(output.stdout).ok()?;
        let secret = secret.trim_end_matches(['\n', '\r']);
        (output.status.success() && !secret.is_empty()).then(|| secret.to_owned())
    }
}

/// Account names are fixed words chosen by the program, never user input.
fn is_account_name(text: &str) -> bool {
    !text.is_empty() && text.len() <= 32 && text.chars().all(|ch| ch.is_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_account_names_are_looked_up() {
        assert!(is_account_name("anthropic"));
        for bad in ["", "-w", "a b", "../x", "Anthropic", "a;b"] {
            assert!(!is_account_name(bad), "{bad:?}");
            assert_eq!(KeychainSecrets.secret(bad), None);
        }
    }

    #[test]
    fn a_missing_secret_is_simply_absent() {
        assert_eq!(KeychainSecrets.secret("cuentaquenoexistenunca"), None);
    }
}
