//! The command that usually comes next: after creating a directory, going
//! into it. Offered at the next prompt, never run on its own.

/// Characters that make a line more than one plain command, or a word more
/// than one name: nothing is offered for lines that have them unquoted.
const SPECIAL: &[char] = &[';', '|', '&', '<', '>', '(', ')', '{', '}', '*', '?', '[', ']', '`'];

/// What the user will probably type after `line` ended with `exit_code`.
///
/// Only `mkdir` with a single directory is understood, and the directory is
/// repeated exactly as it was typed, quotes included, so the shell reads the
/// same name again.
#[must_use]
pub fn follow_up(line: &str, exit_code: i32) -> Option<String> {
    if exit_code != 0 {
        return None;
    }
    let words = raw_words(line)?;
    let mut words = words.into_iter().peekable();
    words.next_if_eq(&"sudo");
    if words.next()? != "mkdir" {
        return None;
    }
    let directory = only_directory(words)?;
    Some(format!("cd {directory}"))
}

/// The single directory among the arguments of `mkdir`, skipping its options.
fn only_directory<'a>(mut arguments: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut directory = None;
    let mut options_ended = false;
    while let Some(argument) = arguments.next() {
        if !options_ended && argument.starts_with('-') {
            options_ended = argument == "--";
            // "-m 755" and "-pm 755" keep the mode in the next word.
            if !argument.starts_with("--") && argument.ends_with('m') {
                arguments.next()?;
            }
            continue;
        }
        // A name starting with a dash would be read by `cd` as an option.
        if directory.is_some() || argument.starts_with('-') {
            return None;
        }
        directory = Some(argument);
    }
    directory
}

/// Splits a plain command into its words, as typed. `None` when the line is
/// not one plain command (pipes, lists, globs, substitutions, open quotes).
fn raw_words(line: &str) -> Option<Vec<&str>> {
    let mut words = Vec::new();
    let mut start = None;
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, ch) {
            (_, '\n') => return None,
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('\''), _) => {}
            (_, '\\') => escaped = true,
            (_, '`' | '$') => return None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(ch),
            (None, _) if SPECIAL.contains(&ch) => return None,
            (None, _) if ch.is_whitespace() => {
                if let Some(from) = start.take() {
                    words.push(&line[from..index]);
                }
                continue;
            }
            (None, _) => {}
        }
        start.get_or_insert(index);
    }
    if quote.is_some() || escaped {
        return None;
    }
    if let Some(from) = start {
        words.push(&line[from..]);
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(line: &str) -> Option<String> {
        follow_up(line, 0)
    }

    #[test]
    fn going_into_a_new_directory_is_offered() {
        assert_eq!(after("mkdir fotos").as_deref(), Some("cd fotos"));
        assert_eq!(after("  mkdir -p a/b/c ").as_deref(), Some("cd a/b/c"));
        assert_eq!(after("mkdir -m 755 web").as_deref(), Some("cd web"));
        assert_eq!(after("mkdir -pm 755 web").as_deref(), Some("cd web"));
        assert_eq!(after("mkdir -- web").as_deref(), Some("cd web"));
        assert_eq!(after("sudo mkdir /srv/datos").as_deref(), Some("cd /srv/datos"));
        assert_eq!(after("mkdir ~/proyectos/nuevo").as_deref(), Some("cd ~/proyectos/nuevo"));
    }

    #[test]
    fn the_name_is_repeated_as_it_was_typed() {
        assert_eq!(after("mkdir 'mis fotos'").as_deref(), Some("cd 'mis fotos'"));
        assert_eq!(after(r#"mkdir "mis fotos""#).as_deref(), Some(r#"cd "mis fotos""#));
        assert_eq!(after(r"mkdir mis\ fotos").as_deref(), Some(r"cd mis\ fotos"));
        assert_eq!(after("mkdir 'a;b'").as_deref(), Some("cd 'a;b'"));
    }

    #[test]
    fn nothing_is_offered_when_the_next_step_is_not_clear() {
        assert_eq!(follow_up("mkdir fotos", 1), None, "it failed");
        assert_eq!(after("mkdir a b"), None, "which one?");
        assert_eq!(after("mkdir"), None);
        assert_eq!(after("mkdir -p"), None);
        assert_eq!(after("mkdir -m"), None);
        assert_eq!(after("ls fotos"), None);
        assert_eq!(after("mkdir -- -raro"), None, "cd would take it for an option");
    }

    #[test]
    fn lines_that_are_more_than_one_plain_command_are_left_alone() {
        for line in [
            "mkdir a && cd a",
            "mkdir a; ls",
            "mkdir {a,b}",
            "mkdir $(date +%s)",
            "mkdir \"$nombre\"",
            "mkdir `date`",
            "mkdir a > /dev/null",
            "mkdir 'sin cerrar",
            "mkdir a\\",
            "mkdir a\nls",
        ] {
            assert_eq!(after(line), None, "{line}");
        }
    }
}
