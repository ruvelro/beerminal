//! macOS per-application preferences.

use std::process::{Command, Stdio};

const DEFAULTS_PROGRAM: &str = "/usr/bin/defaults";

/// Turns off the "press and hold for accents" pop-up for the application
/// with bundle identifier `bundle_id`, so that holding a key repeats it, as
/// expected in a terminal. macOS reads the preference when an application
/// starts, so it takes effect from the next launch.
///
/// Runs in the background and ignores failures: the terminal works without it.
pub fn enable_key_repeat(bundle_id: &str) {
    if !is_bundle_id(bundle_id) {
        return;
    }
    let child = Command::new(DEFAULTS_PROGRAM)
        .args([
            "write",
            bundle_id,
            "ApplePressAndHoldEnabled",
            "-bool",
            "false",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = child {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// Only plain reverse-DNS identifiers are passed on to the system tool.
fn is_bundle_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 255
        && !text.starts_with('-')
        && text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_identifiers_are_accepted() {
        assert!(is_bundle_id("local.beerminal"));
        assert!(is_bundle_id("com.example.my-app2"));
        for bad in ["", "-g", "a b", "a;rm", "../x", "NSGlobalDomain x"] {
            assert!(!is_bundle_id(bad), "{bad:?}");
        }
    }
}
