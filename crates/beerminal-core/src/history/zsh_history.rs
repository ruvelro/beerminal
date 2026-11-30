//! Reading of zsh's own history file, to import it once.

/// zsh stores some bytes "metafied": this marker followed by the byte XOR 32.
const META: u8 = 0x83;

/// Parses the contents of a zsh history file into `(command, timestamp)`
/// pairs, oldest first. Timestamps are `0` when the file does not record them.
#[must_use]
pub fn parse_zsh_history(bytes: &[u8]) -> Vec<(String, i64)> {
    let text = String::from_utf8_lossy(&unmetafy(bytes)).into_owned();
    let mut entries = Vec::new();
    let mut pending = String::new();
    for line in text.split('\n') {
        // A trailing backslash means the command continues on the next line.
        if let Some(continued) = line.strip_suffix('\\').filter(|rest| !ends_escaped(rest)) {
            pending.push_str(continued);
            pending.push('\n');
            continue;
        }
        pending.push_str(line);
        if let Some(entry) = parse_entry(&pending) {
            entries.push(entry);
        }
        pending.clear();
    }
    entries
}

fn unmetafy(bytes: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(bytes.len());
    let mut iter = bytes.iter().copied();
    while let Some(byte) = iter.next() {
        if byte == META {
            if let Some(next) = iter.next() {
                plain.push(next ^ 0x20);
            }
        } else {
            plain.push(byte);
        }
    }
    plain
}

/// Whether `text` ends with an odd number of backslashes.
fn ends_escaped(text: &str) -> bool {
    text.chars().rev().take_while(|ch| *ch == '\\').count() % 2 == 1
}

/// Handles both the plain format and the extended `: <time>:<elapsed>;<command>`.
fn parse_entry(line: &str) -> Option<(String, i64)> {
    let (command, timestamp) = line
        .strip_prefix(": ")
        .and_then(|rest| rest.split_once(';'))
        .and_then(|(header, command)| {
            let timestamp = header.split(':').next()?.trim().parse().ok()?;
            Some((command, timestamp))
        })
        .unwrap_or((line, 0));
    let command = command.trim_end();
    (!command.trim().is_empty()).then(|| (command.to_owned(), timestamp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_format() {
        let entries = parse_zsh_history(b"ls -la\ngit status\n\n");
        assert_eq!(
            entries,
            [("ls -la".to_owned(), 0), ("git status".to_owned(), 0)]
        );
    }

    #[test]
    fn extended_format_keeps_timestamps() {
        let entries = parse_zsh_history(b": 1700000000:0;make test\n: 1700000050:12;echo a;b\n");
        assert_eq!(
            entries,
            [
                ("make test".to_owned(), 1_700_000_000),
                ("echo a;b".to_owned(), 1_700_000_050)
            ]
        );
    }

    #[test]
    fn multi_line_commands_are_joined() {
        let entries = parse_zsh_history(b": 1:0;for x in a b; do\\\necho $x\\\ndone\nls\n");
        assert_eq!(entries[0].0, "for x in a b; do\necho $x\ndone");
        assert_eq!(entries[1].0, "ls");
    }

    #[test]
    fn metafied_bytes_are_decoded() {
        // "ñ" is C3 B1 in UTF-8; zsh writes B1... as-is but metafies bytes 0x83-0x9E.
        // "ã" + combining forms aside, U+00C3..: use "Ã" = C3 83, whose 0x83 is metafied to 83 A3.
        let entries = parse_zsh_history(&[b'e', b'c', b'h', b'o', b' ', 0xC3, 0x83, 0xA3, b'\n']);
        assert_eq!(entries, [("echo Ã".to_owned(), 0)]);
    }

    #[test]
    fn malformed_headers_fall_back_to_plain_text() {
        let entries = parse_zsh_history(b": not a header\n");
        assert_eq!(entries, [(": not a header".to_owned(), 0)]);
    }
}
