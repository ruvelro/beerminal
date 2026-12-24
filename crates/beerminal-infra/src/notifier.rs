//! System notifications, through macOS' `osascript`, and the alert sound.

use std::process::{Command, Stdio};

use beerminal_core::ports::Notifier;

const OSASCRIPT: &str = "/usr/bin/osascript";
/// The texts arrive as arguments of the script, never as part of its
/// source, so nothing in them can be run as AppleScript.
const SCRIPT: &str = "on run argv
display notification (item 2 of argv) with title (item 1 of argv)
end run";
const MAX_CHARS: usize = 200;

/// Shows notifications in the Notification Center.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemNotifier;

impl Notifier for SystemNotifier {
    fn notify(&self, title: &str, body: &str) {
        run_script(&["-e", SCRIPT, "--", &printable(title), &printable(body)]);
    }

    fn bell(&self) {
        // The system's own alert sound, played by this process: nothing is
        // started for it, however often a program rings.
        objc2_app_kit::NSBeep();
    }
}

/// Runs `osascript` without waiting for it; a failure to start is ignored.
fn run_script(arguments: &[&str]) {
    let child = Command::new(OSASCRIPT)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = child {
        // Reap the helper in the background so it does not linger as a zombie.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// `text` without control characters and cut to a sensible length.
fn printable(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_control()).take(MAX_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::printable;

    #[test]
    fn control_characters_are_dropped_and_long_texts_cut() {
        assert_eq!(printable("a\x1b[31mb\nc"), "a[31mbc");
        assert_eq!(printable(&"x".repeat(500)).len(), 200);
    }
}
