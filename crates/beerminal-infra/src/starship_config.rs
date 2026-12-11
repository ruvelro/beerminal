//! A copy of the user's Starship configuration with some modules turned off.
//!
//! Starship has no switch for a module other than its configuration file,
//! which belongs to the user and is never edited: Beerminal writes a copy
//! of its own and points the shells it starts at it (`STARSHIP_CONFIG`).

use std::fs;
use std::path::{Path, PathBuf};

use crate::atomic_write::{write_atomically, Access};

/// A configuration larger than this is not Starship's.
const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

/// Writes to `target` what `source` says plus `modules` disabled, and returns
/// `target`. `None`, with nothing written, if that cannot be done safely:
/// the prompt then stays as the user has it.
#[must_use]
pub fn starship_without(
    modules: &[String],
    source: Option<&Path>,
    target: &Path,
) -> Option<PathBuf> {
    let original = match source.filter(|path| path.is_file()) {
        Some(path) if fs::metadata(path).ok()?.len() > MAX_CONFIG_BYTES => return None,
        Some(path) => fs::read_to_string(path).ok()?,
        // Without a file Starship uses its defaults: only the module is said.
        None => String::new(),
    };
    let mut changed = original;
    for module in modules {
        changed = disable_module(&changed, module)?;
    }
    fs::create_dir_all(target.parent()?).ok()?;
    write_atomically(target, changed.as_bytes(), Access::Private).ok()?;
    Some(target.to_owned())
}

/// `config` with `disabled = true` in the table of `module`; `None` if the
/// result would not say exactly that.
fn disable_module(config: &str, module: &str) -> Option<String> {
    let header = format!("[{module}]");
    let mut lines = Vec::new();
    let mut inside = false;
    let mut found = false;
    for line in config.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            inside = table_name(trimmed) == Some(module);
            lines.push(line);
            if inside {
                found = true;
                lines.push("disabled = true");
            }
        } else if !(inside && sets_disabled(trimmed)) {
            lines.push(line);
        }
    }
    if !found {
        lines.extend(["", header.as_str(), "disabled = true"]);
    }
    let changed = lines.join("\n") + "\n";
    is_disabled(&changed, module).then_some(changed)
}

/// The name in a table header such as `[gcloud]  # comment`.
fn table_name(line: &str) -> Option<&str> {
    let (name, _) = line.strip_prefix('[')?.split_once(']')?;
    Some(name.trim())
}

fn sets_disabled(line: &str) -> bool {
    line.strip_prefix("disabled").is_some_and(|rest| rest.trim_start().starts_with('='))
}

/// Whether `config` is valid and turns `module` off.
fn is_disabled(config: &str, module: &str) -> bool {
    let Ok(table) = config.parse::<toml::Table>() else { return false };
    table.get(module).and_then(|module| module.get("disabled")).and_then(toml::Value::as_bool)
        == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_module_that_is_not_mentioned_is_added_at_the_end() {
        let changed =
            disable_module("format = \"$all\"\n\n[git_branch]\nsymbol = \"b \"\n", "gcloud");
        assert_eq!(
            changed.as_deref(),
            Some(
                "format = \"$all\"\n\n[git_branch]\nsymbol = \"b \"\n\n[gcloud]\ndisabled = true\n"
            )
        );
        assert_eq!(disable_module("", "gcloud").as_deref(), Some("\n[gcloud]\ndisabled = true\n"));
    }

    #[test]
    fn a_module_already_configured_keeps_the_rest_of_its_table() {
        let config =
            "[gcloud] # nube\nsymbol = \"G \"\ndisabled = false\n\n[aws]\ndisabled = false\n";
        let changed = disable_module(config, "gcloud").unwrap();
        assert_eq!(
            changed,
            "[gcloud] # nube\ndisabled = true\nsymbol = \"G \"\n\n[aws]\ndisabled = false\n"
        );
    }

    #[test]
    fn a_configuration_that_cannot_be_changed_safely_is_left_alone() {
        assert_eq!(disable_module("this is = not [toml", "gcloud"), None);
        // Written in a form this does not rewrite: better nothing than a broken prompt.
        assert_eq!(disable_module("gcloud.disabled = false\n", "gcloud"), None);
        assert_eq!(disable_module("gcloud = { symbol = \"G\" }\n", "gcloud"), None);
    }

    #[test]
    fn the_copy_is_written_next_to_beerminals_files_and_the_original_is_untouched() {
        let dir = std::env::temp_dir().join(format!("beerminal-starship-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let source = dir.join("starship.toml");
        fs::write(&source, "add_newline = false\n").unwrap();
        let target = dir.join("data").join("starship.toml");

        let hidden = ["gcloud".to_owned(), "aws".to_owned()];
        assert_eq!(starship_without(&hidden, Some(&source), &target), Some(target.clone()));
        assert_eq!(fs::read_to_string(&source).unwrap(), "add_newline = false\n");
        let copy = fs::read_to_string(&target).unwrap();
        assert!(copy.starts_with("add_newline = false\n"), "{copy}");
        assert!(is_disabled(&copy, "gcloud") && is_disabled(&copy, "aws"), "{copy}");

        // No file of the user's: Starship's defaults, minus the module.
        let alone = dir.join("alone.toml");
        let missing = dir.join("none");
        assert_eq!(starship_without(&hidden[..1], Some(&missing), &alone), Some(alone.clone()));
        assert!(is_disabled(&fs::read_to_string(&alone).unwrap(), "gcloud"));
        let _ = fs::remove_dir_all(&dir);
    }
}
