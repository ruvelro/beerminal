//! Bridges emulator events to the core's session events.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::vte::ansi::Rgb as TermRgb;
use beerminal_core::ports::{EventSink, SessionEvent};
use beerminal_core::screen::Color;
use beerminal_core::shell::ShellEvent;
use beerminal_core::theme::Palette;

/// Indices the emulator uses for the default colors in color queries.
const FOREGROUND_INDEX: usize = 256;
const BACKGROUND_INDEX: usize = 257;
const CURSOR_INDEX: usize = 258;

/// Receives events from the emulator and forwards the relevant ones.
#[derive(Clone)]
pub(crate) struct SessionListener {
    sink: EventSink,
    /// Theme colors, reported to programs that ask (e.g. to detect a dark background).
    palette: Arc<Mutex<Palette>>,
    /// Queue of bytes to write to the PTY. Needed because the emulator
    /// answers some program queries by writing back to it.
    pty_input: Sender<Vec<u8>>,
}

impl SessionListener {
    pub(crate) fn new(sink: EventSink, palette: Palette, pty_input: Sender<Vec<u8>>) -> Self {
        Self {
            sink,
            palette: Arc::new(Mutex::new(palette)),
            pty_input,
        }
    }

    pub(crate) fn set_palette(&self, palette: Palette) {
        // The palette is plain data, so a poisoned lock still holds a usable value.
        *self.palette.lock().unwrap_or_else(PoisonError::into_inner) = palette;
    }

    pub(crate) fn notify_shell(&self, event: ShellEvent) {
        (self.sink)(SessionEvent::Shell(Box::new(event)));
    }

    fn reply_to_program(&self, text: String) {
        // If the PTY is gone the session is ending; nothing to do.
        let _ = self.pty_input.send(text.into_bytes());
    }
}

impl EventListener for SessionListener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => (self.sink)(SessionEvent::ContentChanged),
            Event::Title(title) => (self.sink)(SessionEvent::TitleChanged(title)),
            Event::ResetTitle => (self.sink)(SessionEvent::TitleChanged(String::new())),
            Event::Bell => (self.sink)(SessionEvent::Bell),
            Event::Exit | Event::ChildExit(_) => (self.sink)(SessionEvent::Exited),
            Event::PtyWrite(text) => self.reply_to_program(text),
            Event::ColorRequest(index, format) => {
                let palette = self
                    .palette
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                if let Some(color) = theme_color(&palette, index) {
                    self.reply_to_program(format(color));
                }
            }
            // Clipboard access and size queries are deliberately not answered
            // (see SPEC section 7).
            Event::ClipboardStore(..)
            | Event::ClipboardLoad(..)
            | Event::TextAreaSizeRequest(..)
            | Event::CursorBlinkingChange
            | Event::MouseCursorDirty => {}
        }
    }
}

/// The theme color a program is asking about, if the index is a known one.
fn theme_color(palette: &Palette, index: usize) -> Option<TermRgb> {
    let rgb = match index {
        FOREGROUND_INDEX => palette.foreground,
        BACKGROUND_INDEX => palette.background,
        CURSOR_INDEX => palette.cursor,
        _ => palette.resolve(Color::Indexed(u8::try_from(index).ok()?)),
    };
    Some(TermRgb {
        r: rgb.r,
        g: rgb.g,
        b: rgb.b,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_default_and_indexed_colors() {
        let palette = Palette::default_dark();
        let background = theme_color(&palette, BACKGROUND_INDEX).unwrap();
        assert_eq!(
            (background.r, background.g, background.b),
            (0x16, 0x18, 0x1d)
        );
        let red = theme_color(&palette, 1).unwrap();
        assert_eq!(red.r, palette.ansi[1].r);
    }

    #[test]
    fn unknown_indices_get_no_answer() {
        assert!(theme_color(&Palette::default_dark(), 999).is_none());
    }
}
