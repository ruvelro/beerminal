//! Turns a TOML document into flat `section.key` configuration entries.

use beerminal_core::config::ConfigValue;
use toml::{Table, Value};

/// A flattened entry, or a description of why it could not be read.
pub(crate) type Entry = Result<(String, ConfigValue), String>;

/// Flattens `[section] key = value` tables into `"section.key"` entries.
pub(crate) fn flatten(table: &Table) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (section, value) in table {
        match value {
            Value::Table(inner) => {
                for (key, value) in inner {
                    let name = format!("{section}.{key}");
                    entries.push(
                        scalar(value)
                            .map(|value| (name.clone(), value))
                            .ok_or_else(|| {
                                format!("\"{name}\" must be text, a number or true/false")
                            }),
                    );
                }
            }
            _ => entries.push(Err(format!("\"{section}\" must be a [section]"))),
        }
    }
    entries
}

fn scalar(value: &Value) -> Option<ConfigValue> {
    match value {
        Value::String(text) => Some(ConfigValue::Text(text.clone())),
        Value::Integer(number) => Some(ConfigValue::Number(*number as f64)),
        Value::Float(number) => Some(ConfigValue::Number(*number)),
        Value::Boolean(flag) => Some(ConfigValue::Flag(*flag)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_become_dotted_keys() {
        let table: Table = "[font]\nfamily = \"Menlo\"\nsize = 14\n[paste]\nconfirm = false\n"
            .parse()
            .unwrap();
        let entries: Vec<_> = flatten(&table).into_iter().map(Result::unwrap).collect();
        assert!(entries.contains(&("font.family".to_owned(), ConfigValue::Text("Menlo".into()))));
        assert!(entries.contains(&("font.size".to_owned(), ConfigValue::Number(14.0))));
        assert!(entries.contains(&("paste.confirm".to_owned(), ConfigValue::Flag(false))));
    }

    #[test]
    fn unsupported_shapes_are_reported() {
        let table: Table = "top = 1\n[font]\nsize = [1, 2]\n".parse().unwrap();
        let errors: Vec<_> = flatten(&table)
            .into_iter()
            .filter_map(Result::err)
            .collect();
        assert_eq!(errors.len(), 2);
    }
}
