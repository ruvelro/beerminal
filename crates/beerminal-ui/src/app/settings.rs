//! Reacting to configuration, theme, zoom and focus changes.

use beerminal_core::config::Config;
use winit::window::Theme as WindowTheme;

use super::messages::settings_warning;
use super::notice::Notice;
use super::running::{appearance_of, Running};
use crate::error::UiError;

const FOCUS_IN: &[u8] = b"\x1b[I";
const FOCUS_OUT: &[u8] = b"\x1b[O";

impl Running {
    pub(crate) fn focus_changed(&mut self, focused: bool) -> Result<(), UiError> {
        if self.snapshot.modes.focus_events {
            let report = if focused { FOCUS_IN } else { FOCUS_OUT };
            self.session.write_input(report.to_vec())?;
        }
        // Configuration files are checked when the window regains focus,
        // which avoids keeping a file watcher running.
        if focused && self.settings_source.changed() {
            self.reload_settings()?;
        }
        Ok(())
    }

    pub(crate) fn system_theme_changed(&mut self, theme: WindowTheme) -> Result<(), UiError> {
        self.appearance = appearance_of(Some(theme));
        self.apply_palette();
        Ok(())
    }

    pub(crate) fn scale_changed(&mut self, scale: f32) -> Result<(), UiError> {
        self.scale = scale;
        self.apply_font()
    }

    /// Changes the zoom by `steps` points, or resets it when `steps` is `None`.
    pub(super) fn zoom(&mut self, steps: Option<i32>) -> Result<(), UiError> {
        self.zoom_steps = steps.map_or(0, |steps| self.zoom_steps + steps);
        self.apply_font()
    }

    fn reload_settings(&mut self) -> Result<(), UiError> {
        self.settings = self.settings_source.load();
        self.prompt.set_redaction(self.settings.config.redact_history);
        self.ai_provider = (self.ai_factory)(&self.settings.config);
        self.assistant.set_provider(self.ai_provider.clone());
        self.notice = settings_warning(&self.settings.warnings).map(Notice::info);
        self.apply_palette();
        self.apply_font()
    }

    fn apply_palette(&mut self) {
        let palette = self.palette().clone();
        self.session.set_palette(&palette);
        self.renderer.invalidate();
        self.request_redraw();
    }

    fn apply_font(&mut self) -> Result<(), UiError> {
        let config = &self.settings.config;
        let size = (config.font_size + self.zoom_steps as f32)
            .clamp(Config::MIN_FONT_SIZE, Config::MAX_FONT_SIZE);
        // Keep the step count in range so zooming back responds immediately.
        self.zoom_steps = (size - config.font_size).round() as i32;
        self.renderer.reconfigure(
            &config.font_family,
            size * self.scale,
            config.padding * self.scale,
        )?;
        self.fit_grid()
    }
}
