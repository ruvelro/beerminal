//! Window titles requested by terminal programs.

const MAX_TITLE_CHARS: usize = 200;

/// Makes a program-supplied title safe to show: no control characters and a bounded length.
///
/// Titles come from untrusted output (any program, or a file shown with
/// `cat`, can set one), so they are never used verbatim.
#[must_use]
pub fn sanitize_title(raw: &str) -> String {
    raw.chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_TITLE_CHARS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_control_characters() {
        assert_eq!(sanitize_title("vim\x1b[31m \u{7}notes\n"), "vim[31m notes");
    }

    #[test]
    fn truncates_long_titles() {
        let long = "ñ".repeat(500);
        assert_eq!(sanitize_title(&long).chars().count(), MAX_TITLE_CHARS);
    }
}
