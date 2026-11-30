//! Decides what goes into the history.

use crate::redaction::redact;

/// Returns the text to remember for `command`, or `None` if it must not be stored.
///
/// A command typed with a leading space is never stored: that is the
/// conventional way to keep something out of the history.
#[must_use]
pub fn command_to_store(command: &str, redact_secrets: bool) -> Option<String> {
    if command.starts_with(char::is_whitespace) {
        return None;
    }
    let trimmed = command.trim_end();
    if trimmed.is_empty() {
        return None;
    }
    Some(if redact_secrets {
        redact(trimmed)
    } else {
        trimmed.to_owned()
    })
}

/// Turns commands read from a shell's history file (oldest first) into
/// entries to import: at most `limit` of the newest, filtered like live commands.
#[must_use]
pub fn entries_to_import(
    parsed: Vec<(String, i64)>,
    redact_secrets: bool,
    limit: usize,
) -> Vec<super::entry::HistoryEntry> {
    let skip = parsed.len().saturating_sub(limit);
    parsed
        .into_iter()
        .skip(skip)
        .filter_map(|(command, started_at)| {
            let command = command_to_store(&command, redact_secrets)?;
            Some(super::entry::HistoryEntry {
                command,
                cwd: None,
                exit_code: None,
                started_at,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_commands_are_stored_trimmed() {
        assert_eq!(
            command_to_store("ls -la  \n", true).as_deref(),
            Some("ls -la")
        );
    }

    #[test]
    fn leading_space_and_empty_commands_are_skipped() {
        assert_eq!(command_to_store(" export TOKEN=abc", true), None);
        assert_eq!(command_to_store("\tls", true), None);
        assert_eq!(command_to_store("   ", false), None);
        assert_eq!(command_to_store("", false), None);
    }

    #[test]
    fn imports_keep_the_newest_and_apply_the_same_rules() {
        let parsed = vec![
            ("old".to_owned(), 1),
            (" hidden".to_owned(), 2),
            ("export TOKEN=x".to_owned(), 3),
            ("new".to_owned(), 4),
        ];
        let entries = entries_to_import(parsed, true, 3);
        let commands: Vec<&str> = entries.iter().map(|entry| entry.command.as_str()).collect();
        assert_eq!(commands, ["export TOKEN=[REDACTED]", "new"]);
        assert_eq!(entries[1].started_at, 4);
    }

    #[test]
    fn redaction_is_optional() {
        let command = "export API_TOKEN=abc123";
        assert_eq!(command_to_store(command, false).as_deref(), Some(command));
        assert_eq!(
            command_to_store(command, true).as_deref(),
            Some("export API_TOKEN=[REDACTED]")
        );
    }
}
