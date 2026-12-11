//! Telling the user that a long command ended while they were elsewhere,
//! or that a program rang the bell.

use std::time::{Duration, Instant};

use beerminal_core::block::Block;
use beerminal_core::redaction::redact;

use super::messages::{command_failed_title, duration_text, COMMAND_DONE_TITLE};
use super::running::Running;
use winit::window::UserAttentionType;

const MAX_COMMAND_CHARS: usize = 80;
/// Bells closer together than this sound as one.
const BELL_GAP: Duration = Duration::from_millis(300);

impl Running {
    /// A program rang the bell: plays the alert sound (`bell.sound`) and,
    /// if the window is in the background, asks for attention in the Dock.
    pub(super) fn ring_bell(&mut self) {
        if !self.focused {
            self.gpu.window().request_user_attention(Some(UserAttentionType::Informational));
        }
        let now = Instant::now();
        let too_soon = self.last_bell.is_some_and(|last| now.duration_since(last) < BELL_GAP);
        if self.settings.config.bell_sound && !too_soon {
            self.last_bell = Some(now);
            self.notifier.bell();
        }
    }

    /// Notifies about `block` if it took long enough to be worth it.
    pub(super) fn notify_finished(&self, block: &Block) {
        let threshold = self.settings.config.notify_after_seconds;
        if let Some((title, body)) = long_command_notice(block, threshold) {
            self.notifier.notify(&title, &body);
        }
    }
}

/// The title and text of the notification for `block`, if it ran for at
/// least `threshold_seconds` (0 means never notify).
fn long_command_notice(block: &Block, threshold_seconds: u32) -> Option<(String, String)> {
    let duration = block.duration?;
    if threshold_seconds == 0 || duration < Duration::from_secs(u64::from(threshold_seconds)) {
        return None;
    }
    let title = match block.exit_code {
        Some(code) if code != 0 => command_failed_title(code),
        _ => COMMAND_DONE_TITLE.to_owned(),
    };
    // The notification outlives the window and shows on a locked screen.
    let command: String = redact(&block.command).chars().take(MAX_COMMAND_CHARS).collect();
    Some((title, format!("{command} · {}", duration_text(duration))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use beerminal_core::shell::ShellContext;

    fn block(seconds: u64, exit_code: i32) -> Block {
        Block {
            id: 1,
            command: "cargo build --release".to_owned(),
            context: ShellContext::default(),
            extent: None,
            exit_code: Some(exit_code),
            started_at: Duration::ZERO,
            duration: Some(Duration::from_secs(seconds)),
        }
    }

    #[test]
    fn only_long_commands_notify() {
        assert_eq!(long_command_notice(&block(9, 0), 10), None);
        assert_eq!(long_command_notice(&block(3600, 0), 0), None, "turned off");
        let (title, body) = long_command_notice(&block(75, 0), 10).unwrap();
        assert_eq!(title, "Comando terminado");
        assert_eq!(body, "cargo build --release · 1 min 15 s");
    }

    #[test]
    fn failures_say_so() {
        let (title, body) = long_command_notice(&block(12, 2), 10).unwrap();
        assert_eq!(title, "Comando fallido (código 2)");
        assert_eq!(body, "cargo build --release · 12 s");
    }
}
