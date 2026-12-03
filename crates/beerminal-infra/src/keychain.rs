//! API keys kept in the macOS Keychain.

use std::io::Write;
use std::process::{Command, Stdio};

use beerminal_core::ports::SecretStore;

const SECURITY_PROGRAM: &str = "/usr/bin/security";
/// The Keychain "service" all of Beerminal's secrets are stored under.
const SERVICE: &str = "beerminal";

/// Reads and writes secrets with the system's `security` tool. A key can
/// also be added by hand with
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

    fn store(&self, account: &str, secret: &str) -> Result<(), String> {
        if !is_account_name(account) || !is_storable(secret) {
            return Err("the key has spaces, quotes or other characters a key cannot have".into());
        }
        // The key travels on the tool's standard input, not as an argument:
        // arguments can be seen by other processes while the tool runs.
        let command =
            format!("add-generic-password -U -s {SERVICE} -a {account} -w \"{secret}\"\n");
        let mut tool = Command::new(SECURITY_PROGRAM)
            .arg("-i")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())?;
        let sent = match tool.stdin.take() {
            Some(mut input) => input.write_all(command.as_bytes()),
            None => Ok(()),
        };
        let finished = tool.wait();
        sent.and(finished).map_err(|error| error.to_string())?;
        // The tool does not report failures reliably: check what was kept.
        if self.secret(account).as_deref() == Some(secret) {
            Ok(())
        } else {
            Err("the Keychain did not keep the key".to_owned())
        }
    }
}

/// Whether `secret` can be written inside double quotes on the tool's
/// command line without being able to end them or add anything else.
fn is_storable(secret: &str) -> bool {
    let plain = |ch: char| ch.is_ascii_graphic() && !matches!(ch, '"' | '\\' | '\'');
    !secret.is_empty() && secret.len() <= 512 && secret.chars().all(plain)
}

/// Account names are fixed words chosen by the program, never user input.
fn is_account_name(text: &str) -> bool {
    !text.is_empty() && text.len() <= 32 && text.chars().all(|ch| ch.is_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_keys_are_stored() {
        assert!(is_storable("sk-ant-api03_AbC.123/+="));
        for bad in ["", "con espacio", "comilla\"", "barra\\", "simple'", "línea\nnueva", "ñ"] {
            assert!(!is_storable(bad), "{bad:?}");
            assert!(KeychainSecrets.store("anthropic", bad).is_err());
        }
        assert!(KeychainSecrets.store("Cuenta Rara", "abc").is_err());
    }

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
