//! Scripts of the `package.json` in the working directory.

use std::path::Path;

use super::Source;
use crate::completion::{Candidate, CandidateKind, Environment};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

pub(crate) struct NpmScripts;

impl Source for NpmScripts {
    fn candidates(&self, _word: &str, env: &Environment<'_>) -> Vec<Candidate> {
        let Some(cwd) = env.cwd else {
            return Vec::new();
        };
        env.files
            .read(&Path::new(cwd).join("package.json"), MAX_FILE_BYTES)
            .map(|bytes| script_names(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default()
            .into_iter()
            .map(|name| Candidate::new(name, CandidateKind::Script))
            .collect()
    }
}

/// The keys of the top-level `"scripts"` object.
///
/// This is a small scanner rather than a JSON parser: it only needs to walk
/// one object, tracking strings and nesting so that braces and colons inside
/// script commands are not mistaken for structure.
fn script_names(json: &str) -> Vec<String> {
    let Some(start) = json.find("\"scripts\"") else {
        return Vec::new();
    };
    let Some(open) = json[start..].find('{').map(|offset| start + offset + 1) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let mut depth = 0usize;
    let mut expecting_key = true;
    let mut chars = json[open..].chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                let text = read_string(&mut chars);
                if depth == 0 && expecting_key {
                    names.push(text);
                }
            }
            '{' | '[' => depth += 1,
            '}' | ']' if depth == 0 => break,
            '}' | ']' => depth -= 1,
            ':' if depth == 0 => expecting_key = false,
            ',' if depth == 0 => expecting_key = true,
            _ => {}
        }
    }
    names
}

/// Reads the rest of a JSON string whose opening quote was just consumed.
fn read_string(chars: &mut impl Iterator<Item = char>) -> String {
    let mut text = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => break,
            '\\' => text.extend(chars.next()),
            other => text.push(other),
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_names_are_the_keys_only() {
        let json = r#"{
            "name": "demo",
            "scripts": {
                "build": "tsc && node -e \"console.log({a: 1})\"",
                "test:unit": "vitest run",
                "start": "node ."
            },
            "dependencies": { "left-pad": "1.0.0" }
        }"#;
        assert_eq!(script_names(json), ["build", "test:unit", "start"]);
    }

    #[test]
    fn missing_or_malformed_scripts_give_nothing() {
        assert!(script_names("{\"name\": \"x\"}").is_empty());
        assert!(script_names("{\"scripts\": 3}").is_empty());
        assert_eq!(script_names("{\"scripts\": {\"a\": \"b\""), ["a"]);
    }
}
