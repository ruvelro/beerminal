//! Removal of secrets from free text, such as the output of a program.
//!
//! Unlike a command line, output has no shell syntax: a `#` does not start a
//! comment and an apostrophe does not open a string. Text is therefore
//! searched line by line for the shapes secrets take.

use std::ops::Range;

use super::keys::redact_private_keys;
use super::{names, tokens, MASK};

/// A user name this long in a URL is a token, not a name (`https://TOKEN@host`).
const MIN_URL_TOKEN_LEN: usize = 20;
const MIN_BEARER_LEN: usize = 16;
const BEARER: &str = "bearer ";
/// Variables whose name looks sensitive (`pwd`) but hold a directory.
const DIRECTORY_VARIABLES: [&str; 2] = ["PWD", "OLDPWD"];

/// Returns `text` with anything that looks like a secret replaced by a mask.
///
/// A best-effort safety net based on common shapes; it cannot recognise
/// every secret.
#[must_use]
pub fn redact_text(text: &str) -> String {
    redact_private_keys(text).split_inclusive('\n').map(redact_line).collect()
}

/// Masks the secrets in one line (or one word of a command).
pub(super) fn redact_line(line: &str) -> String {
    let line = mask_each(line, next_named_value);
    let line = mask_each(&line, next_bearer_token);
    let line = mask_each(&line, next_url_secret);
    tokens::mask_known_tokens(&line, MASK)
}

/// Replaces every range that `next` finds, searching on after each one.
fn mask_each(line: &str, next: fn(&str) -> Option<Range<usize>>) -> String {
    let mut output = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(found) = next(rest) {
        output.push_str(&rest[..found.start]);
        output.push_str(MASK);
        rest = &rest[found.end..];
    }
    output.push_str(rest);
    output
}

/// The value of the first `name=value`, `name: value` or `"name": "value"`
/// whose name is that of a secret.
fn next_named_value(text: &str) -> Option<Range<usize>> {
    let mut from = 0;
    while let Some(name) = next_name(text, from) {
        from = name.end;
        let sensitive = names::is_sensitive(&text[name.clone()])
            && !DIRECTORY_VARIABLES.contains(&&text[name.clone()]);
        let value = sensitive.then(|| value_after(text, name.end)).flatten();
        if let Some(value) = value.filter(|value| &text[value.clone()] != MASK) {
            return Some(value);
        }
    }
    None
}

fn next_name(text: &str, from: usize) -> Option<Range<usize>> {
    let start = from + text[from..].find(is_name_char)?;
    let len = text[start..].find(|ch| !is_name_char(ch)).unwrap_or(text.len() - start);
    Some(start..start + len)
}

fn is_name_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.')
}

/// The value that follows a name ending at `name_end`, if a `=` or `:`
/// comes next (allowing for the quote that closes a quoted name).
fn value_after(text: &str, name_end: usize) -> Option<Range<usize>> {
    let after_name = text[name_end..].strip_prefix(['"', '\'']).unwrap_or(&text[name_end..]);
    let after_name = after_name.trim_start_matches([' ', '\t']);
    let separator = after_name.chars().next().filter(|ch| matches!(ch, '=' | ':'))?;
    let after_separator = &after_name[1..];
    // `auth::login` is a path and `token://` a scheme, not a value.
    if separator == ':' && after_separator.starts_with([':', '/']) {
        return None;
    }
    let value = after_separator.trim_start_matches([' ', '\t']);
    let start = text.len() - value.len();
    let (start, len) = match value.chars().next()? {
        quote @ ('"' | '\'') => (start + 1, value[1..].find(quote).unwrap_or(value.len() - 1)),
        // A header or a YAML value runs to the end of the line.
        _ if separator == ':' => (start, value.find(['"', '\'']).unwrap_or(value.len())),
        _ => (start, value.find(is_value_end).unwrap_or(value.len())),
    };
    let len = text[start..start + len].trim_end().len();
    (len > 0).then_some(start..start + len)
}

fn is_value_end(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '&' | ';' | ',' | '"' | '\'' | ')' | '}')
}

/// The token after the first `Bearer ` that is long enough to be one.
fn next_bearer_token(text: &str) -> Option<Range<usize>> {
    let lowered = text.to_ascii_lowercase();
    lowered.match_indices(BEARER).find_map(|(found, _)| {
        let start = found + BEARER.len();
        let len = text[start..].find(|ch| !is_credential_char(ch)).unwrap_or(text.len() - start);
        (len >= MIN_BEARER_LEN).then_some(start..start + len)
    })
}

fn is_credential_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '+' | '/' | '=' | '~')
}

/// The password of the first `scheme://user:password@host`, or the whole
/// user part when it is long enough to be a token.
fn next_url_secret(text: &str) -> Option<Range<usize>> {
    text.match_indices("://").find_map(|(scheme_end, _)| {
        let start = scheme_end + 3;
        let authority = &text[start..];
        let authority = &authority[..authority.find(is_authority_end).unwrap_or(authority.len())];
        let user_info = &authority[..authority.rfind('@')?];
        let secret = match user_info.find(':') {
            Some(colon) => start + colon + 1..start + user_info.len(),
            None if user_info.len() >= MIN_URL_TOKEN_LEN => start..start + user_info.len(),
            None => return None,
        };
        (!secret.is_empty() && &text[secret.clone()] != MASK).then_some(secret)
    })
}

fn is_authority_end(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '/' | '?' | '#' | '"' | '\'')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_in_output_are_masked_whatever_surrounds_them() {
        let token = format!("ghp_{}", "a1B2".repeat(9));
        let cases = [
            // What shell syntax would hide: comments and stray apostrophes.
            ("#12 0.31 API_TOKEN=abc123", "#12 0.31 API_TOKEN=[REDACTED]"),
            ("# DB_PASSWORD=hunter2", "# DB_PASSWORD=[REDACTED]"),
            ("it's here\nexport API_TOKEN=xyz\n", "it's here\nexport API_TOKEN=[REDACTED]\n"),
            // Configuration files and structured data.
            ("password: hunter2", "password: [REDACTED]"),
            ("  secret_key: \"s3 cr3t\"  # nota", "  secret_key: \"[REDACTED]\"  # nota"),
            (r#"{"password":"x y","user":"ana"}"#, r#"{"password":"[REDACTED]","user":"ana"}"#),
            (r#"{"accessToken": "abc", "n": 1}"#, r#"{"accessToken": "[REDACTED]", "n": 1}"#),
            ("PGPASSWORD=x STRIPE_KEY=y psql", "PGPASSWORD=[REDACTED] STRIPE_KEY=[REDACTED] psql"),
            // Requests.
            ("> Authorization: Bearer abc.def", "> Authorization: [REDACTED]"),
            ("GET /x?api_key=SECRET&page=2 HTTP/1.1", "GET /x?api_key=[REDACTED]&page=2 HTTP/1.1"),
            ("password=abc&user=ana", "password=[REDACTED]&user=ana"),
            ("sent bearer abcdefghijklmnop1234 ok", "sent bearer [REDACTED] ok"),
            // URLs.
            (
                "fatal: https://ana:hunter2@example.com/r.git",
                "fatal: https://ana:[REDACTED]@example.com/r.git",
            ),
            ("https://0123456789abcdef01234567@github.com/x", "https://[REDACTED]@github.com/x"),
        ];
        for (text, expected) in cases {
            assert_eq!(redact_text(text), expected);
        }
        assert_eq!(redact_text(&format!("usado: {token}.")), "usado: [REDACTED]");
        let key =
            "x\n-----BEGIN PGP PRIVATE KEY BLOCK-----\nabc\n-----END PGP PRIVATE KEY BLOCK-----\n";
        assert_eq!(redact_text(key), "x\n[REDACTED]\n");
    }

    #[test]
    fn ordinary_output_is_untouched() {
        for text in [
            "error[E0308]: mismatched types\n  --> src/main.rs:4:5\n",
            "SyntaxError: Unexpected token '<' in JSON at position 0",
            "fatal: unable to access 'https://github.com/ana/repo.git/'",
            "ssh: connect to host ana@example.com port 22: Connection refused",
            "use crate::auth::login;",
            "PWD=/Users/ana/proyecto",
            "sort --key=2 notas.txt",
            "Bearer of bad news",
            "test result: ok. 3 passed; 0 failed",
            "password:",
        ] {
            assert_eq!(redact_text(text), text);
        }
    }
}
