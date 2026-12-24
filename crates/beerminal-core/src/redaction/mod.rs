//! Removal of secrets from command lines before they are stored or sent anywhere.

mod keys;
mod names;
mod text;
mod tokens;

pub use text::redact_text;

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

/// Programs whose `-p` takes a password as its next argument.
const PASSWORD_FLAG_PROGRAMS: &[&str] = &["sshpass"];
/// Programs whose `login` subcommand takes a password after `-p`.
const CONTAINER_TOOLS: &[&str] = &["docker", "podman"];
/// Programs that take the password glued to `-p` (`-phunter2`).
const ATTACHED_PASSWORD_PROGRAMS: &[&str] =
    &["mysql", "mariadb", "mysqldump", "mysqladmin", "7z", "7za", "7zz"];
/// Programs whose capital `-P` takes a password as its next argument.
const ARCHIVE_TOOLS: &[&str] = &["zip", "unzip"];

/// Returns `command` with anything that looks like a secret replaced by a mask.
///
/// This is a best-effort safety net based on common shapes; it cannot
/// recognise every secret.
#[must_use]
pub fn redact(command: &str) -> String {
    let command = keys::redact_private_keys(command);
    let mut output = String::with_capacity(command.len());
    let mut copied = 0;
    let mut previous = String::new();

    let words = shell_words(&command);
    let programs: Vec<String> =
        words.iter().map(|range| unquoted(&command[range.clone()]).to_lowercase()).collect();
    let runs = |names: &[&str]| programs.iter().any(|word| names.contains(&word.as_str()));
    let password_flag = runs(PASSWORD_FLAG_PROGRAMS) || (runs(CONTAINER_TOOLS) && runs(&["login"]));
    let attached_password = runs(ATTACHED_PASSWORD_PROGRAMS);
    let archive_password = runs(ARCHIVE_TOOLS);
    // As written: `unzip -p` prints a file, `unzip -P` takes a password.
    let mut previous_as_written = String::new();

    for range in words {
        let word = &command[range.clone()];
        let replacement = if follows_secret_introducer(&previous)
            || (password_flag && previous == "-p")
            || (archive_password && previous_as_written == "-P")
        {
            MASK.to_owned()
        } else if matches!(previous.as_str(), "-u" | "--user") {
            mask_after_colon(word)
        } else if attached_password && word.len() > 2 && word.starts_with("-p") {
            format!("-p{MASK}")
        } else {
            redact_word(word)
        };
        output.push_str(&command[copied..range.start]);
        output.push_str(&replacement);
        copied = range.end;
        previous_as_written = unquoted(word).to_owned();
        previous = previous_as_written.to_lowercase();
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
        // Only a plain name: in `'https://x?api_key=a&n=1'` the value ends earlier.
        let plain = name.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.'));
        if plain && names::is_sensitive(name) {
            return format!("{name}={MASK}");
        }
    }
    text::redact_line(word)
}

/// `user:password` → `user:[REDACTED]`, as given to `curl -u`.
fn mask_after_colon(word: &str) -> String {
    match word.split_once(':') {
        Some((user, password)) if !password.trim_matches(['"', '\'']).is_empty() => {
            let quote = password.chars().next_back().filter(|ch| matches!(ch, '"' | '\''));
            let mut masked = format!("{user}:{MASK}");
            masked.extend(quote);
            masked
        }
        _ => redact_word(word),
    }
}

fn unquoted(word: &str) -> &str {
    word.trim_matches(|ch| ch == '"' || ch == '\'')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_commands_are_untouched() {
        for command in ["ls -la", "git commit -m 'fix token parsing'", "echo $HOME", "make KEY=1"] {
            assert_eq!(redact(command), command);
        }
    }

    #[test]
    fn sensitive_assignments_are_masked() {
        assert_eq!(redact("export GITHUB_TOKEN=abc123"), "export GITHUB_TOKEN=[REDACTED]");
        assert_eq!(redact("DB_PASSWORD='s3 cr3t' ./run"), "DB_PASSWORD=[REDACTED] ./run");
        assert_eq!(redact("curl --api-key=xyz host"), "curl --api-key=[REDACTED] host");
    }

    #[test]
    fn values_after_secret_flags_are_masked_even_when_quoted() {
        assert_eq!(redact("mysql --password \"my pass\" db"), "mysql --password [REDACTED] db");
        assert_eq!(
            redact("curl -H 'Authorization: Bearer abc.def' x"),
            "curl -H 'Authorization: [REDACTED]' x"
        );
        assert_eq!(
            redact("curl -H Authorization: Bearer abcdef x"),
            "curl -H Authorization: Bearer [REDACTED] x"
        );
    }

    #[test]
    fn archive_passwords_are_masked_and_printing_a_file_is_not() {
        assert_eq!(redact("zip -P hunter2 a.zip notas"), "zip -P [REDACTED] a.zip notas");
        assert_eq!(redact("unzip -P hunter2 a.zip"), "unzip -P [REDACTED] a.zip");
        assert_eq!(redact("unzip -p a.zip notas.txt"), "unzip -p a.zip notas.txt");
        assert_eq!(redact("7z x -phunter2 a.7z"), "7z x -p[REDACTED] a.7z");
    }

    #[test]
    fn url_passwords_are_masked() {
        assert_eq!(
            redact("git clone https://ana:hunter2@example.com/r.git"),
            "git clone https://ana:[REDACTED]@example.com/r.git"
        );
        assert_eq!(redact("curl https://example.com/a:b@c"), "curl https://example.com/a:b@c");
        assert_eq!(redact("ssh ana@example.com"), "ssh ana@example.com");
    }

    #[test]
    fn well_known_token_shapes_are_masked_anywhere() {
        let token = format!("ghp_{}", "a1B2".repeat(9));
        assert_eq!(redact(&format!("echo {token} | pbcopy")), "echo [REDACTED] | pbcopy");
        assert_eq!(
            redact(&format!("curl -H 'Authorization: token {token}' x")),
            "curl -H 'Authorization: [REDACTED]' x"
        );
        assert_eq!(
            redact("aws configure set key AKIAIOSFODNN7EXAMPLE"),
            "aws configure set key [REDACTED]"
        );
    }

    #[test]
    fn passwords_given_to_common_tools_are_masked() {
        for (command, expected) in [
            ("curl -u ana:hunter2 https://x", "curl -u ana:[REDACTED] https://x"),
            ("curl --user 'ana:hunter 2' x", "curl --user 'ana:[REDACTED]' x"),
            ("curl -u ana https://x", "curl -u ana https://x"),
            ("mysql -uroot -phunter2 db", "mysql -uroot -p[REDACTED] db"),
            ("sshpass -p hunter2 ssh host", "sshpass -p [REDACTED] ssh host"),
            ("docker login -u ana -p hunter2", "docker login -u ana -p [REDACTED]"),
            ("docker run -p 8080:80 nginx", "docker run -p 8080:80 nginx"),
            ("ssh -p 2222 host", "ssh -p 2222 host"),
            ("PGPASSWORD=x psql", "PGPASSWORD=[REDACTED] psql"),
            (
                "kubectl create secret generic s --from-literal=password=x",
                "kubectl create secret generic s --from-literal=password=[REDACTED]",
            ),
            (
                "curl 'https://api/x?api_key=SECRET&n=1'",
                "curl 'https://api/x?api_key=[REDACTED]&n=1'",
            ),
            ("curl -d '{\"password\":\"x\"}' h", "curl -d '{\"password\":\"[REDACTED]\"}' h"),
        ] {
            assert_eq!(redact(command), expected);
        }
    }

    #[test]
    fn private_key_blocks_are_masked() {
        let command =
            "echo '-----BEGIN OPENSSH PRIVATE KEY-----\nabc\ndef\n-----END OPENSSH PRIVATE KEY-----' > k";
        assert_eq!(redact(command), "echo '[REDACTED]' > k");
        assert_eq!(redact("echo -----BEGIN RSA PRIVATE KEY-----\nabc"), "echo [REDACTED]");
    }
}
