//! Commands for which a non-zero exit code is not an error.

/// Programs that report "not found" or "different" through their exit code.
const QUIET_FAILURES: &[&str] =
    &["grep", "egrep", "fgrep", "rg", "ag", "diff", "cmp", "test", "[", "[[", "false", "which"];

/// Whether `command` failing is most likely normal, so offering help with it
/// would only be noise. Being interrupted (exit codes above 128) also counts.
#[must_use]
pub fn fails_by_design(command: &str, exit_code: i32) -> bool {
    if exit_code > 128 {
        return true;
    }
    // In a pipeline the exit code is the last stage's.
    let last_stage = command.rsplit(['|', ';', '&']).next().unwrap_or(command);
    let program = last_stage.split_whitespace().next().unwrap_or_default();
    let name = program.rsplit('/').next().unwrap_or(program);
    QUIET_FAILURES.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_and_comparisons_fail_quietly() {
        assert!(fails_by_design("grep -r patron src", 1));
        assert!(fails_by_design("cat x | /usr/bin/grep y", 1));
        assert!(fails_by_design("diff a b", 1));
        assert!(fails_by_design("[ -f x ]", 1));
    }

    #[test]
    fn interruptions_are_not_errors_to_explain() {
        assert!(fails_by_design("sleep 100", 130));
        assert!(fails_by_design("make", 143));
    }

    #[test]
    fn real_failures_are_offered() {
        assert!(!fails_by_design("cargo build", 101));
        assert!(!fails_by_design("grep x y | wc -l", 1));
        assert!(!fails_by_design("git psuh", 1));
        assert!(!fails_by_design("", 1));
    }
}
