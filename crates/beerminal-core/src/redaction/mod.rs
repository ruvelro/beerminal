//! Removal of secrets from command lines before they are stored or sent anywhere.

mod names;
mod tokens;

use crate::highlight::shell_words;

const MASK: &str = "[REDACTED]";

/// Flags whose following argument is a secret.
const SECRET_FLAGS: &[&str] = &[
    "--password",
    "--passwd",
    "--pass",
    "--token",
    "--secret",
    "--api-key",
    "--apikey",
    "--access-token",
    "--auth-token",
    "--passphrase",
    "--client-secret",
];

/// Returns `command` with anything that looks like a secret replaced by a mask.
///
/// This is a best-effort safety net based on common shapes; it cannot
/// recognise every secret.
#[must_use]
pub fn redact(command: &str) -> String {
    let command = redact_private_keys(command);
    let mut output = String::with_capacity(command.len());
    let mut copied = 0;
    let mut previous = String::new();

    for range in shell_words(&command) {
        let word = &command[range.clone()];
        let replacement = if follows_secret_introducer(&previous) {
            MASK.to_owned()
        } else {
            redact_word(word)
        };
        output.push_str(&command[copied..range.start]);
        output.push_str(&replacement);
        copied = range.end;
        previous = unquoted(word).to_lowercase();
    }
    output.push_str(&command[copied..]);
    output
}

/// Whether the word after `previous` is a secret value.
fn follows_secret_introducer(previous: &str) -> bool {
    SECRET_FLAGS.contains(&previous) || matches!(previous, "bearer" | "basic")
}

fn redact_word(word: &str) -> String {
    if let Some((name, _)) = word.split_once('=') {
        if names::is_sensitive(name) {
            return format!("{name}={MASK}");
        }
    }
    tokens::mask_known_tokens(&mask_url_password(word), MASK)
}

/// `scheme://user:password@host` → `scheme://user:[REDACTED]@host`.
fn mask_url_password(word: &str) -> String {
    let Some(scheme_end) = word.find("://") else {
        return word.to_owned();
    };
    let authority_start = scheme_end + 3;
    let rest = &word[authority_start..];
    let authority = &rest[..rest.find('/').unwrap_or(rest.len())];
    let Some(at) = authority.rfind('@') else {
        return word.to_owned();
    };
    let Some(colon) = authority[..at].find(':') else {
        return word.to_owned();
    };
    let password = authority_start + colon + 1..authority_start + at;
    format!("{}{MASK}{}", &word[..password.start], &word[password.end..])
}

/// Replaces PEM private key blocks, which may span several lines.
fn redact_private_keys(command: &str) -> String {
    const BEGIN: &str = "-----BEGIN";
    const END_MARK: &str = "PRIVATE KEY-----";
    let mut output = String::new();
    let mut rest = command;
    while let Some(start) = rest.find(BEGIN) {
        let Some(header_end) = rest[start..]
            .find(END_MARK)
            .map(|i| start + i + END_MARK.len())
        else {
            break;
        };
        // The block ends at the matching "-----END ... PRIVATE KEY-----", or runs to the end.
        let end = rest[header_end..]
            .find(END_MARK)
            .map_or(rest.len(), |i| header_end + i + END_MARK.len());
        output.push_str(&rest[..start]);
        output.push_str(MASK);
        rest = &rest[end..];
    }
    output.push_str(rest);
    output
}

fn unquoted(word: &str) -> &str {
    word.trim_matches(|ch| ch == '"' || ch == '\'')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_commands_are_untouched() {
        for command in [
            "ls -la",
            "git commit -m 'fix token parsing'",
            "echo $HOME",
            "make KEY=1",
        ] {
            assert_eq!(redact(command), command);
        }
    }

    #[test]
    fn sensitive_assignments_are_masked() {
        assert_eq!(
            redact("export GITHUB_TOKEN=abc123"),
            "export GITHUB_TOKEN=[REDACTED]"
        );
        assert_eq!(
            redact("DB_PASSWORD='s3 cr3t' ./run"),
            "DB_PASSWORD=[REDACTED] ./run"
        );
        assert_eq!(
            redact("curl --api-key=xyz host"),
            "curl --api-key=[REDACTED] host"
        );
    }

    #[test]
    fn values_after_secret_flags_are_masked_even_when_quoted() {
        assert_eq!(
            redact("mysql --password \"my pass\" db"),
            "mysql --password [REDACTED] db"
        );
        assert_eq!(
            redact("curl -H 'Authorization: Bearer abc.def' x"),
            "curl -H 'Authorization: Bearer abc.def' x",
            "a header inside one quoted word is handled by token shapes, not by position"
        );
        assert_eq!(
            redact("curl -H Authorization: Bearer abcdef x"),
            "curl -H Authorization: Bearer [REDACTED] x"
        );
    }

    #[test]
    fn url_passwords_are_masked() {
        assert_eq!(
            redact("git clone https://ana:hunter2@example.com/r.git"),
            "git clone https://ana:[REDACTED]@example.com/r.git"
        );
        assert_eq!(
            redact("curl https://example.com/a:b@c"),
            "curl https://example.com/a:b@c"
        );
        assert_eq!(redact("ssh ana@example.com"), "ssh ana@example.com");
    }

    #[test]
    fn well_known_token_shapes_are_masked_anywhere() {
        let token = format!("ghp_{}", "a1B2".repeat(9));
        assert_eq!(
            redact(&format!("echo {token} | pbcopy")),
            "echo [REDACTED] | pbcopy"
        );
        assert_eq!(
            redact(&format!("curl -H 'Authorization: token {token}' x")),
            "curl -H 'Authorization: token [REDACTED]' x"
        );
        assert_eq!(
            redact("aws configure set key AKIAIOSFODNN7EXAMPLE"),
            "aws configure set key [REDACTED]"
        );
    }

    #[test]
    fn private_key_blocks_are_masked() {
        let command =
            "echo '-----BEGIN OPENSSH PRIVATE KEY-----\nabc\ndef\n-----END OPENSSH PRIVATE KEY-----' > k";
        assert_eq!(redact(command), "echo '[REDACTED]' > k");
        assert_eq!(
            redact("echo -----BEGIN RSA PRIVATE KEY-----\nabc"),
            "echo [REDACTED]"
        );
    }
}
