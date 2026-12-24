//! Recognises variable and option names that hold secrets.

const SENSITIVE_WORDS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "pass",
    "passphrase",
    "secret",
    "token",
    "apikey",
    "credential",
    "credentials",
    "auth",
    "authorization",
    "sshpass",
    // What makes a presigned address work (`X-Amz-Signature`, `sig`).
    "signature",
    "sig",
];

/// Endings that make a longer word sensitive (`PGPASSWORD`, `accessToken`).
const SENSITIVE_ENDINGS: &[&str] = &["password", "passwd", "token", "secret"];

/// Words that are sensitive only when followed by `key` (`api_key`, `access-key`...).
const KEY_QUALIFIERS: &[&str] = &["api", "access", "private", "secret", "signing", "encryption"];

/// Whether `name` (for example `GITHUB_TOKEN` or `--api-key`) names a secret.
pub(super) fn is_sensitive(name: &str) -> bool {
    let lowered = name.trim_start_matches('-').to_lowercase();
    let parts: Vec<&str> = lowered.split(['_', '-', '.']).filter(|part| !part.is_empty()).collect();
    parts.iter().any(|part| SENSITIVE_WORDS.contains(part))
        || parts.iter().any(|part| SENSITIVE_ENDINGS.iter().any(|ending| part.ends_with(ending)))
        || parts.windows(2).any(|pair| KEY_QUALIFIERS.contains(&pair[0]) && pair[1] == "key")
        // `STRIPE_KEY`, `openai-key`: some service's key. A bare `KEY` is not.
        || (parts.len() >= 2 && parts.last() == Some(&"key"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_names() {
        for name in [
            "PASSWORD",
            "db_password",
            "GITHUB_TOKEN",
            "--api-key",
            "AWS_SECRET_ACCESS_KEY",
            "Auth",
            "PGPASSWORD",
            "accessToken",
            "clientSecret",
            "STRIPE_KEY",
            "Authorization",
            "SSHPASS",
            "X-Amz-Signature",
            "sig",
        ] {
            assert!(is_sensitive(name), "{name}");
        }
    }

    #[test]
    fn ordinary_names() {
        for name in ["PATH", "KEY", "AUTHOR", "TOKENIZER", "--key-file", "PASSENGER", "keyboard"] {
            assert!(!is_sensitive(name), "{name}");
        }
    }
}
