//! Parsing and authentication of shell marks.

use super::context::ShellContext;
use super::nonce::SessionNonce;

/// An event reported by an integrated shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellMark {
    /// The shell is about to draw its prompt.
    PromptStart,
    /// The user submitted `command` and it is about to run.
    CommandStart { command: String },
    /// The last command finished.
    CommandEnd { exit_code: i32 },
    /// Where the shell is now.
    Context(ShellContext),
    /// The prompt is drawn and the shell is waiting for a command line.
    PromptEnd,
    /// The names the shell knows: what it would accept as a command (aliases,
    /// functions, builtins and programs in its search path) and its variables.
    Names {
        commands: Vec<String>,
        variables: Vec<String>,
    },
}

/// Parses the payload of a mark (`<nonce>;<event>;key=value...`).
///
/// Returns `None` for anything that is not a well-formed mark carrying this
/// session's nonce; such input must be ignored, never trusted.
#[must_use]
pub fn parse_mark(payload: &[u8], nonce: &SessionNonce) -> Option<ShellMark> {
    let mut fields = payload.split(|byte| *byte == b';');
    if !nonce.matches(fields.next()?) {
        return None;
    }
    let event = fields.next()?;
    let fields: Vec<(&[u8], &[u8])> = fields.filter_map(split_field).collect();
    let value = |key: &str| {
        fields
            .iter()
            .find(|(name, _)| *name == key.as_bytes())
            .and_then(|(_, raw)| decode(raw))
    };
    match event {
        b"prompt-start" => Some(ShellMark::PromptStart),
        b"command-start" => Some(ShellMark::CommandStart {
            command: value("cmd")?,
        }),
        b"command-end" => Some(ShellMark::CommandEnd {
            exit_code: value("status")?.parse().ok()?,
        }),
        b"context" => Some(ShellMark::Context(ShellContext {
            cwd: value("cwd"),
            user: value("user"),
            host: value("host"),
            shell: value("shell"),
            history_file: value("histfile"),
        })),
        b"prompt-end" => Some(ShellMark::PromptEnd),
        b"names" => {
            let words = |key: &str| {
                value(key).map(|list| list.split_whitespace().map(str::to_owned).collect())
            };
            Some(ShellMark::Names {
                commands: words("list")?,
                variables: words("vars").unwrap_or_default(),
            })
        }
        _ => None,
    }
}

fn split_field(field: &[u8]) -> Option<(&[u8], &[u8])> {
    let separator = field.iter().position(|byte| *byte == b'=')?;
    Some((&field[..separator], &field[separator + 1..]))
}

/// Decodes a percent-encoded value. Rejects invalid escapes and invalid UTF-8.
fn decode(raw: &[u8]) -> Option<String> {
    let mut bytes = Vec::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((&byte, tail)) = rest.split_first() {
        if byte == b'%' {
            let hex = std::str::from_utf8(tail.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            rest = &tail[2..];
        } else {
            bytes.push(byte);
            rest = tail;
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nonce() -> SessionNonce {
        SessionNonce::from_random([0x11; 16])
    }

    fn parse(event: &str) -> Option<ShellMark> {
        parse_mark(format!("{};{event}", nonce().as_str()).as_bytes(), &nonce())
    }

    #[test]
    fn simple_events_parse() {
        assert_eq!(parse("prompt-start"), Some(ShellMark::PromptStart));
        assert_eq!(
            parse("command-end;status=130"),
            Some(ShellMark::CommandEnd { exit_code: 130 })
        );
    }

    #[test]
    fn values_are_percent_decoded() {
        let mark = parse("command-start;cmd=echo a%3B echo 100%25%0Aline2").unwrap();
        let expected = "echo a; echo 100%\nline2".to_owned();
        assert_eq!(mark, ShellMark::CommandStart { command: expected });
    }

    #[test]
    fn context_fields_are_optional() {
        let mark = parse("context;cwd=/tmp/año;host=mac.local").unwrap();
        let ShellMark::Context(context) = mark else {
            panic!("not a context mark")
        };
        assert_eq!(context.cwd.as_deref(), Some("/tmp/año"));
        assert_eq!(context.host.as_deref(), Some("mac.local"));
        assert_eq!(context.user, None);
    }

    #[test]
    fn prompt_end_and_names_parse() {
        assert_eq!(parse("prompt-end"), Some(ShellMark::PromptEnd));
        let names = parse("names;list=ls  gst cd%3Bx;vars=HOME PATH").unwrap();
        let expected = ShellMark::Names {
            commands: vec!["ls".to_owned(), "gst".to_owned(), "cd;x".to_owned()],
            variables: vec!["HOME".to_owned(), "PATH".to_owned()],
        };
        assert_eq!(names, expected);
        let without_variables = parse("names;list=ls").unwrap();
        assert!(
            matches!(without_variables, ShellMark::Names { variables, .. } if variables.is_empty())
        );
    }

    #[test]
    fn marks_without_the_right_nonce_are_rejected() {
        let other = SessionNonce::from_random([0x22; 16]);
        let forged = format!("{};command-end;status=0", other.as_str());
        assert_eq!(parse_mark(forged.as_bytes(), &nonce()), None);
        assert_eq!(parse_mark(b"command-end;status=0", &nonce()), None);
        assert_eq!(parse_mark(b"", &nonce()), None);
    }

    #[test]
    fn malformed_marks_are_rejected() {
        for event in [
            "",
            "unknown",
            "command-end",
            "command-end;status=abc",
            "command-start",
        ] {
            assert_eq!(parse(event), None, "{event}");
        }
        assert_eq!(parse("command-start;cmd=bad%zz"), None);
        assert_eq!(parse("command-start;cmd=truncated%4"), None);
        assert_eq!(parse("command-start;cmd=%ff%fe"), None);
    }
}
