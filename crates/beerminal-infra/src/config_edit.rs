//! Changing one entry of `config.toml` without touching the rest of it.
//!
//! The file is the user's: its comments, order and spacing are kept. The
//! edit is done on the text, line by line, and then checked by parsing the
//! result: it is only accepted if it means exactly the old configuration
//! with that one entry changed.

use beerminal_core::config::ConfigValue;
use toml::{Table, Value};

/// `text` with the entry `key` (`section.name`) set to `value`, or removed
/// when `value` is `None`.
pub(crate) fn with_entry(
    text: &str,
    key: &str,
    value: Option<&ConfigValue>,
) -> Result<String, String> {
    let (section, name) = key.split_once('.').ok_or("the setting has no section")?;
    let value = value.map(toml_value).transpose()?;
    let rendered = value.as_ref().map(render);

    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    match lines.iter().position(|line| section_name(line) == Some(section)) {
        Some(header) => edit_section(&mut lines, header, name, rendered),
        None => {
            if let Some(rendered) = rendered {
                if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push(format!("[{section}]"));
                lines.push(format!("{name} = {rendered}"));
            }
        }
    }
    let edited = lines.join("\n") + "\n";
    let expected = expected_table(text, section, name, value)?;
    let actual: Table = edited.parse().map_err(|_| UNSAFE_EDIT.to_owned())?;
    if actual == expected {
        Ok(edited)
    } else {
        Err(UNSAFE_EDIT.to_owned())
    }
}

const UNSAFE_EDIT: &str = "config.toml is written in a way that cannot be edited safely";

/// Sets or removes `name` among the lines of the section that starts at `header`.
fn edit_section(lines: &mut Vec<String>, header: usize, name: &str, rendered: Option<String>) {
    let body = header + 1;
    let end = lines[body..]
        .iter()
        .position(|line| section_name(line).is_some())
        .map_or(lines.len(), |offset| body + offset);
    let existing = (body..end).find(|&index| entry_name(&lines[index]) == Some(name));
    match (existing, rendered) {
        (Some(index), Some(rendered)) => {
            let comment = trailing_comment(&lines[index]).to_owned();
            lines[index] = format!("{name} = {rendered}{comment}");
        }
        (Some(index), None) => {
            lines.remove(index);
        }
        (None, Some(rendered)) => {
            // After the section's last line with content, before blank lines.
            let last = (header..end).rfind(|&index| !lines[index].trim().is_empty());
            lines.insert(last.unwrap_or(header) + 1, format!("{name} = {rendered}"));
        }
        (None, None) => {}
    }
}

/// What the configuration must mean after the edit.
fn expected_table(
    text: &str,
    section: &str,
    name: &str,
    value: Option<Value>,
) -> Result<Table, String> {
    let mut table: Table =
        text.parse().map_err(|_| "config.toml has errors; fix them first".to_owned())?;
    match value {
        Some(value) => {
            let entry = table.entry(section).or_insert_with(|| Value::Table(Table::new()));
            entry.as_table_mut().ok_or(UNSAFE_EDIT)?.insert(name.to_owned(), value);
        }
        None => {
            if let Some(entries) = table.get_mut(section).and_then(Value::as_table_mut) {
                entries.remove(name);
            }
        }
    }
    Ok(table)
}

/// The name in a `[section]` line.
fn section_name(line: &str) -> Option<&str> {
    let inner = line.trim_start().strip_prefix('[')?;
    let (name, _) = inner.split_once(']')?;
    (!name.starts_with('[')).then_some(name.trim())
}

/// The name in a `name = value` line.
fn entry_name(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let (name, _) = line.split_once('=')?;
    (!line.starts_with('#')).then_some(name.trim())
}

/// The `# comment` at the end of an entry line, with the spaces before it.
fn trailing_comment(line: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        match (quote, ch) {
            (None, '#') => return &line[line[..index].trim_end().len()..],
            (None, '"' | '\'') => quote = Some(ch),
            (Some('"'), '\\') if !escaped => {
                escaped = true;
                continue;
            }
            (Some(open), _) if open == ch && !escaped => quote = None,
            _ => {}
        }
        escaped = false;
    }
    ""
}

fn toml_value(value: &ConfigValue) -> Result<Value, String> {
    match value {
        ConfigValue::Text(text) if text.chars().any(char::is_control) => {
            Err("the text has control characters".to_owned())
        }
        ConfigValue::Text(text) => Ok(Value::String(text.clone())),
        ConfigValue::Number(number) if !number.is_finite() => Err("not a number".to_owned()),
        ConfigValue::Number(number) if number.fract() == 0.0 => Ok(Value::Integer(*number as i64)),
        ConfigValue::Number(number) => Ok(Value::Float(*number)),
        ConfigValue::Flag(flag) => Ok(Value::Boolean(*flag)),
    }
}

/// `value` as it is written in a TOML file.
fn render(value: &Value) -> String {
    match value {
        Value::String(text) => {
            format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
        }
        Value::Integer(number) => number.to_string(),
        Value::Float(number) => number.to_string(),
        Value::Boolean(flag) => flag.to_string(),
        // `toml_value` only produces the kinds above.
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(raw: &str) -> ConfigValue {
        ConfigValue::Text(raw.to_owned())
    }

    const FILE: &str = "# mi configuración\n[font]\nfamily = \"Menlo\"  # la de siempre\nsize = 13\n\n[ai]\nprovider = \"none\"\n";

    #[test]
    fn an_existing_entry_changes_in_place_keeping_comments() {
        let edited = with_entry(FILE, "font.family", Some(&text("Fira \"Code\""))).unwrap();
        assert_eq!(
            edited,
            FILE.replace("\"Menlo\"", "\"Fira \\\"Code\\\"\""),
            "only the value changes"
        );
        let edited = with_entry(FILE, "font.size", Some(&ConfigValue::Number(14.5))).unwrap();
        assert!(edited.contains("size = 14.5\n"));
    }

    #[test]
    fn a_new_entry_goes_at_the_end_of_its_section() {
        let edited = with_entry(FILE, "font.ligatures", Some(&ConfigValue::Flag(true))).unwrap();
        assert!(edited.contains("size = 13\nligatures = true\n\n[ai]"), "{edited}");
        let edited = with_entry(FILE, "ai.model", Some(&text("x"))).unwrap();
        assert!(edited.ends_with("provider = \"none\"\nmodel = \"x\"\n"));
    }

    #[test]
    fn a_missing_section_is_added_and_an_empty_file_works() {
        let edited = with_entry(FILE, "bell.sound", Some(&ConfigValue::Flag(false))).unwrap();
        assert!(edited.ends_with("provider = \"none\"\n\n[bell]\nsound = false\n"));
        let fresh = with_entry("", "bell.sound", Some(&ConfigValue::Flag(false))).unwrap();
        assert_eq!(fresh, "[bell]\nsound = false\n");
    }

    #[test]
    fn removing_an_entry_deletes_its_line() {
        let edited = with_entry(FILE, "font.size", None).unwrap();
        assert!(!edited.contains("size"));
        assert_eq!(with_entry(FILE, "ai.model", None).unwrap(), FILE);
        assert_eq!(with_entry(FILE, "shell.program", None).unwrap(), FILE);
    }

    #[test]
    fn a_hash_inside_a_string_is_not_a_comment() {
        let file = "[snippets]\na = \"echo # no\" # sí\n";
        let edited = with_entry(file, "snippets.a", Some(&text("ls"))).unwrap();
        assert_eq!(edited, "[snippets]\na = \"ls\" # sí\n");
    }

    #[test]
    fn files_that_cannot_be_edited_line_by_line_are_refused() {
        // A dotted key outside its section: a second `font.size` would be an error.
        let dotted = "font.size = 13\n";
        assert!(with_entry(dotted, "font.size", Some(&ConfigValue::Number(14.0))).is_err());
        // A multi-line string that looks like a section and an entry.
        let tricky = "[snippets]\na = \"\"\"\n[font]\nsize = 1\n\"\"\"\n";
        assert!(with_entry(tricky, "font.size", Some(&ConfigValue::Number(14.0))).is_err());
        assert!(with_entry("not toml [", "font.size", None).is_err());
        assert!(with_entry(FILE, "font.family", Some(&text("a\nb"))).is_err());
    }
}
