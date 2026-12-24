//! API keys kept in the macOS Keychain.
//!
//! There are two ways in. A signed application asks the system directly:
//! the items it creates belong to its signature, and macOS asks the user
//! before giving them to any other program. A build without a lasting
//! signature would be asked for permission after every rebuild, so it goes
//! through the system's `security` tool instead, whose items any program of
//! the user can read with that same tool.

use std::io::Write;
use std::process::{Command, Stdio};

use beerminal_core::ports::SecretStore;
use security_framework::passwords::{get_generic_password, set_generic_password};

const SECURITY_PROGRAM: &str = "/usr/bin/security";
/// The Keychain "service" of the secrets kept through the `security` tool.
const TOOL_SERVICE: &str = "beerminal";
/// The Keychain "service" of the secrets that belong to the application's signature.
const OWN_SERVICE: &str = "net.ruvelro.beerminal";

/// The secrets of Beerminal in the Keychain.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeychainSecrets {
    /// Whether the items belong to the application's signature.
    owned: bool,
}

impl KeychainSecrets {
    /// For a build without a lasting signature: through the `security`
    /// tool. A key can also be added by hand with
    /// `security add-generic-password -s beerminal -a <account> -w`.
    #[must_use]
    pub fn through_the_tool() -> Self {
        Self { owned: false }
    }

    /// For the signed application: items only it can read without the
    /// user being asked. Those kept through the tool by an earlier version
    /// move over the first time they are needed.
    #[must_use]
    pub fn owned_by_the_application() -> Self {
        Self { owned: true }
    }

    /// The secret of `account` among the application's own items.
    fn own_secret(account: &str) -> Option<String> {
        text_of(get_generic_password(OWN_SERVICE, account).ok()?)
    }

    /// The secret an earlier version kept through the tool, moved to the
    /// application's own items.
    fn adopted_secret(account: &str) -> Option<String> {
        let secret = tool_secret(account)?;
        set_generic_password(OWN_SERVICE, account, secret.as_bytes()).ok()?;
        // Only once it is safely kept is the old copy removed.
        if Self::own_secret(account).as_deref() == Some(secret.as_str()) {
            forget_tool_secret(account);
        }
        Some(secret)
    }
}

impl SecretStore for KeychainSecrets {
    fn secret(&self, account: &str) -> Option<String> {
        if !is_account_name(account) {
            return None;
        }
        if self.owned {
            Self::own_secret(account).or_else(|| Self::adopted_secret(account))
        } else {
            tool_secret(account)
        }
    }

    fn store(&self, account: &str, secret: &str) -> Result<(), String> {
        if !is_account_name(account) || !is_storable(secret) {
            return Err("the key has spaces, quotes or other characters a key cannot have".into());
        }
        if self.owned {
            set_generic_password(OWN_SERVICE, account, secret.as_bytes())
                .map_err(|error| error.to_string())?;
            // The new key is the one that counts: an old copy must not outlive it.
            forget_tool_secret(account);
        } else {
            store_with_tool(account, secret)?;
        }
        // Check what was kept rather than trust the answer.
        if self.secret(account).as_deref() == Some(secret) {
            Ok(())
        } else {
            Err("the Keychain did not keep the key".to_owned())
        }
    }
}

fn text_of(bytes: Vec<u8>) -> Option<String> {
    String::from_utf8(bytes).ok().filter(|secret| !secret.is_empty())
}

/// The secret of `account` kept through the `security` tool.
fn tool_secret(account: &str) -> Option<String> {
    let output = Command::new(SECURITY_PROGRAM)
        .args(["find-generic-password", "-s", TOOL_SERVICE, "-a", account, "-w"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let secret = String::from_utf8(output.stdout).ok()?;
    let secret = secret.trim_end_matches(['\n', '\r']);
    (output.status.success() && !secret.is_empty()).then(|| secret.to_owned())
}

fn store_with_tool(account: &str, secret: &str) -> Result<(), String> {
    // The key travels on the tool's standard input, not as an argument:
    // arguments can be seen by other processes while the tool runs.
    let command =
        format!("add-generic-password -U -s {TOOL_SERVICE} -a {account} -w \"{secret}\"\n");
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
    sent.and(finished).map(drop).map_err(|error| error.to_string())
}

/// Removes the copy of `account`'s secret kept through the tool, if any.
fn forget_tool_secret(account: &str) {
    let _ = Command::new(SECURITY_PROGRAM)
        .args(["delete-generic-password", "-s", TOOL_SERVICE, "-a", account])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Removes `account`'s secret from the application's own items.
#[cfg(test)]
fn forget_own_secret(account: &str) {
    let _ = security_framework::passwords::delete_generic_password(OWN_SERVICE, account);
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
            assert!(KeychainSecrets::through_the_tool().store("anthropic", bad).is_err());
        }
        assert!(KeychainSecrets::through_the_tool().store("Cuenta Rara", "abc").is_err());
    }

    #[test]
    fn only_plain_account_names_are_looked_up() {
        assert!(is_account_name("anthropic"));
        for bad in ["", "-w", "a b", "../x", "Anthropic", "a;b"] {
            assert!(!is_account_name(bad), "{bad:?}");
            assert_eq!(KeychainSecrets::through_the_tool().secret(bad), None);
        }
    }

    #[test]
    fn a_missing_secret_is_simply_absent() {
        assert_eq!(KeychainSecrets::through_the_tool().secret("cuentaquenoexistenunca"), None);
    }

    #[test]
    fn the_application_s_own_items_are_checked_the_same_way() {
        let own = KeychainSecrets::owned_by_the_application();
        assert!(own.store("anthropic", "con espacio").is_err());
        assert_eq!(own.secret("../x"), None);
        assert_eq!(own.secret("cuentaquenoexistenunca"), None);
    }

    /// Writes to the real Keychain, so it only runs when asked for:
    /// `cargo test -p beerminal-infra keychain -- --ignored`.
    #[test]
    #[ignore = "writes to the user's Keychain"]
    fn a_key_kept_through_the_tool_moves_to_the_application_s_items() {
        let (account, key) = ("beerminalprobe", "not-a-secret-123");
        forget_own_secret(account);
        KeychainSecrets::through_the_tool().store(account, key).unwrap();

        let own = KeychainSecrets::owned_by_the_application();
        assert_eq!(own.secret(account).as_deref(), Some(key), "taken over");
        assert_eq!(tool_secret(account), None, "and no longer where anyone can read it");
        assert_eq!(own.secret(account).as_deref(), Some(key), "still there");

        own.store(account, "another-456").unwrap();
        assert_eq!(own.secret(account).as_deref(), Some("another-456"));
        forget_own_secret(account);
        assert_eq!(own.secret(account), None);
    }
}
