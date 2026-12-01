//! Snippets: saved command lines with named blanks (`{{name}}`) to fill in.

/// A saved command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    pub name: String,
    pub command: String,
}

const OPEN: &str = "{{";
const CLOSE: &str = "}}";

impl Snippet {
    pub const MAX_NAME_CHARS: usize = 60;
    pub const MAX_COMMAND_CHARS: usize = 2000;

    /// Builds a snippet, refusing names and commands that could not be
    /// shown or typed safely (empty, too long, or with control characters).
    #[must_use]
    pub fn new(name: &str, command: &str) -> Option<Self> {
        let fits = |text: &str, max: usize| {
            !text.trim().is_empty()
                && text.chars().count() <= max
                && !text.chars().any(char::is_control)
        };
        (fits(name, Self::MAX_NAME_CHARS) && fits(command, Self::MAX_COMMAND_CHARS))
            .then(|| Self { name: name.trim().to_owned(), command: command.trim().to_owned() })
    }

    /// The names of the blanks, in order of appearance and without repeats.
    #[must_use]
    pub fn parameters(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        for piece in pieces(&self.command) {
            if let Piece::Blank(name) = piece {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    /// The command with each blank replaced by its value. `values` follow
    /// the order of [`Snippet::parameters`]; blanks without a value stay.
    #[must_use]
    pub fn fill(&self, values: &[String]) -> String {
        let names = self.parameters();
        let mut filled = String::with_capacity(self.command.len());
        for piece in pieces(&self.command) {
            match piece {
                Piece::Text(text) => filled.push_str(text),
                Piece::Blank(name) => {
                    let value = names.iter().position(|known| *known == name);
                    match value.and_then(|index| values.get(index)) {
                        Some(value) => filled.push_str(value),
                        None => filled.extend([OPEN, name, CLOSE]),
                    }
                }
            }
        }
        filled
    }
}

enum Piece<'a> {
    Text(&'a str),
    Blank(&'a str),
}

/// Splits a command into literal text and blanks. Braces that do not form
/// a well-named blank are literal text.
fn pieces(command: &str) -> Vec<Piece<'_>> {
    let mut found = Vec::new();
    let mut rest = command;
    while let Some(start) = rest.find(OPEN) {
        let after = &rest[start + OPEN.len()..];
        let name = after.find(CLOSE).map(|end| &after[..end]).filter(|name| is_name(name));
        match name {
            Some(name) => {
                found.push(Piece::Text(&rest[..start]));
                found.push(Piece::Blank(name));
                rest = &after[name.len() + CLOSE.len()..];
            }
            None => {
                found.push(Piece::Text(&rest[..start + OPEN.len()]));
                rest = after;
            }
        }
    }
    found.push(Piece::Text(rest));
    found
}

fn is_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(command: &str) -> Snippet {
        Snippet::new("prueba", command).unwrap()
    }

    #[test]
    fn blanks_are_listed_once_in_order() {
        let copy = snippet("scp {{archivo}} {{host}}:/tmp && ssh {{host}} ls {{archivo}}");
        assert_eq!(copy.parameters(), ["archivo", "host"]);
        assert!(snippet("git status").parameters().is_empty());
    }

    #[test]
    fn blanks_are_filled_everywhere_they_appear() {
        let copy = snippet("ssh {{host}} tail -f {{log}} # {{host}}");
        let values = ["web1".to_owned(), "/var/log/app.log".to_owned()];
        assert_eq!(copy.fill(&values), "ssh web1 tail -f /var/log/app.log # web1");
        assert_eq!(copy.fill(&values[..1]), "ssh web1 tail -f {{log}} # web1");
    }

    #[test]
    fn braces_that_are_not_blanks_stay_as_typed() {
        let awk = snippet("awk '{{print $1}}' {{f}} && echo {{}} {{a b}} {{sin cerrar");
        assert_eq!(awk.parameters(), ["f"]);
        assert_eq!(
            awk.fill(&["x.txt".to_owned()]),
            "awk '{{print $1}}' x.txt && echo {{}} {{a b}} {{sin cerrar"
        );
    }

    #[test]
    fn unusable_snippets_are_refused() {
        assert!(Snippet::new("", "ls").is_none());
        assert!(Snippet::new("x", "  ").is_none());
        assert!(Snippet::new("x", "echo a\nrm -rf b").is_none(), "one line only");
        assert!(Snippet::new("x", &"a".repeat(2001)).is_none());
        assert_eq!(
            Snippet::new(" x ", " ls ").unwrap(),
            Snippet { name: "x".into(), command: "ls".into() }
        );
    }
}
