//! What the model proposed, after checking that it is well formed.

const MAX_EXPLANATION_CHARS: usize = 1_200;
const MAX_COMMAND_CHARS: usize = 2_000;
const MAX_PATCH_BYTES: usize = 64 * 1024;

/// A change to one text file: replace `find`, which must appear exactly
/// once, with `replace`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePatch {
    /// The file, relative to the working directory or absolute.
    pub path: String,
    pub find: String,
    pub replace: String,
}

/// The single thing the model suggests doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposedAction {
    /// Run this command line instead.
    Command(String),
    Patch(FilePatch),
}

/// The model's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnosis {
    pub explanation: String,
    pub action: Option<ProposedAction>,
}

impl Diagnosis {
    /// Builds a diagnosis from the fields of the model's reply.
    ///
    /// The reply is untrusted: it was written by a model reading terminal
    /// output that anyone may have influenced. Control characters are
    /// removed, sizes are bounded, and an action that is not complete and
    /// sensible is dropped rather than repaired. An empty explanation makes
    /// the whole reply invalid.
    #[must_use]
    pub fn from_reply(
        explanation: &str,
        action: &str,
        command: &str,
        path: &str,
        find: &str,
        replace: &str,
    ) -> Option<Self> {
        let explanation = shown_explanation(explanation);
        if explanation.is_empty() {
            return None;
        }
        let action = match action {
            "command" => command_action(command),
            "patch" => patch_action(path, find, replace),
            _ => None,
        };
        Some(Self { explanation, action })
    }
}

/// An explanation as it can be shown: no control characters, bounded.
pub(super) fn shown_explanation(explanation: &str) -> String {
    clean(explanation, false).trim().chars().take(MAX_EXPLANATION_CHARS).collect()
}

fn command_action(command: &str) -> Option<ProposedAction> {
    let command = clean(command, true);
    let command = command.trim();
    let valid = !command.is_empty() && command.chars().count() <= MAX_COMMAND_CHARS;
    valid.then(|| ProposedAction::Command(command.to_owned()))
}

fn patch_action(path: &str, find: &str, replace: &str) -> Option<ProposedAction> {
    let path = path.trim();
    let valid = !path.is_empty()
        && !path.chars().any(char::is_control)
        && !find.is_empty()
        && find != replace
        && find.len() <= MAX_PATCH_BYTES
        && replace.len() <= MAX_PATCH_BYTES;
    valid.then(|| {
        ProposedAction::Patch(FilePatch {
            path: path.to_owned(),
            find: find.to_owned(),
            replace: replace.to_owned(),
        })
    })
}

/// Removes control characters; line breaks survive only where they make sense.
fn clean(text: &str, keep_newlines: bool) -> String {
    text.chars()
        .filter(|ch| !ch.is_control() || *ch == '\t' || (*ch == '\n' && keep_newlines))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(
        action: &str,
        command: &str,
        path: &str,
        find: &str,
        replace: &str,
    ) -> Option<Diagnosis> {
        Diagnosis::from_reply("Falta un paréntesis.", action, command, path, find, replace)
    }

    #[test]
    fn a_command_proposal() {
        let diagnosis = reply("command", "  git push origin main \n", "", "", "").unwrap();
        assert_eq!(
            diagnosis.action,
            Some(ProposedAction::Command("git push origin main".to_owned()))
        );
        assert_eq!(diagnosis.explanation, "Falta un paréntesis.");
    }

    #[test]
    fn a_patch_proposal() {
        let diagnosis = reply("patch", "", "src/main.rs", "foo(", "foo()").unwrap();
        let Some(ProposedAction::Patch(patch)) = diagnosis.action else { panic!("no patch") };
        assert_eq!((patch.path.as_str(), patch.find.as_str()), ("src/main.rs", "foo("));
    }

    #[test]
    fn escape_sequences_cannot_ride_along() {
        let diagnosis = Diagnosis::from_reply(
            "Mira\x1b]52;c;ZXZpbA==\x07 esto\n",
            "command",
            "ls\x1b[2J\x08 -la",
            "",
            "",
            "",
        )
        .unwrap();
        assert!(!diagnosis.explanation.chars().any(char::is_control));
        assert_eq!(diagnosis.action, Some(ProposedAction::Command("ls[2J -la".to_owned())));
    }

    #[test]
    fn incomplete_or_pointless_actions_are_dropped() {
        for (action, command, path, find, replace) in [
            ("none", "ls", "", "", ""),
            ("command", "   ", "", "", ""),
            ("patch", "", "", "a", "b"),
            ("patch", "", "f", "", "b"),
            ("patch", "", "f", "igual", "igual"),
            ("patch", "", "f\nx", "a", "b"),
            ("delete-everything", "rm", "", "", ""),
        ] {
            let diagnosis = reply(action, command, path, find, replace).unwrap();
            assert_eq!(diagnosis.action, None, "{action} {command:?} {path:?}");
        }
    }

    #[test]
    fn a_reply_without_explanation_is_invalid() {
        assert_eq!(Diagnosis::from_reply(" \n", "command", "ls", "", "", ""), None);
        let long = Diagnosis::from_reply(&"a".repeat(5000), "none", "", "", "", "").unwrap();
        assert_eq!(long.explanation.chars().count(), MAX_EXPLANATION_CHARS);
    }
}
