//! Reading the model's JSON answer.

use beerminal_core::diagnosis::Diagnosis;
use beerminal_core::ports::AiError;
use serde_json::Value;

/// Parses the text a model answered with into a diagnosis.
///
/// Models without enforced output sometimes wrap the JSON in a code fence or
/// a sentence, so the outermost object is located first. Fields are then
/// validated by the core, which trusts none of them.
pub(crate) fn diagnosis_from_text(text: &str) -> Result<Diagnosis, AiError> {
    let invalid = || AiError::InvalidReply("it is not the expected JSON object".to_owned());
    let start = text.find('{').ok_or_else(invalid)?;
    let end = text.rfind('}').ok_or_else(invalid)?;
    let object: Value =
        serde_json::from_str(text.get(start..=end).ok_or_else(invalid)?).map_err(|_| invalid())?;
    let field = |name: &str| object[name].as_str().unwrap_or_default();
    Diagnosis::from_reply(
        field("explanation"),
        field("action"),
        field("command"),
        field("path"),
        field("find"),
        field("replace"),
    )
    .ok_or_else(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use beerminal_core::diagnosis::ProposedAction;

    #[test]
    fn a_plain_object_is_read() {
        let text = r#"{"explanation":"Errata.","action":"command","command":"git push","path":"","find":"","replace":""}"#;
        let diagnosis = diagnosis_from_text(text).unwrap();
        assert_eq!(diagnosis.action, Some(ProposedAction::Command("git push".to_owned())));
    }

    #[test]
    fn surrounding_text_and_missing_fields_are_tolerated() {
        let text = "Claro:\n```json\n{\"explanation\": \"No existe el archivo.\", \"action\": \"none\"}\n```";
        let diagnosis = diagnosis_from_text(text).unwrap();
        assert_eq!(
            (diagnosis.explanation.as_str(), diagnosis.action),
            ("No existe el archivo.", None)
        );
    }

    #[test]
    fn anything_else_is_an_error() {
        for text in
            ["", "no json here", "{broken", "[1, 2]", r#"{"action": "command", "command": "ls"}"#]
        {
            assert!(diagnosis_from_text(text).is_err(), "{text:?}");
        }
    }
}
