//! Reacting to configuration, theme, zoom and focus changes.

use beerminal_core::config::Config;
use beerminal_core::theme::Theme;
use winit::window::Theme as WindowTheme;

use super::messages::settings_warning;
use super::notice::Notice;
use super::running::{appearance_of, Running};
use crate::error::UiError;

const FOCUS_IN: &[u8] = b"\x1b[I";
const FOCUS_OUT: &[u8] = b"\x1b[O";

impl Running {
    pub(crate) fn focus_changed(&mut self, focused: bool) -> Result<(), UiError> {
        self.focused = focused;
        if self.tab.snapshot.modes.focus_events {
            let report = if focused { FOCUS_IN } else { FOCUS_OUT };
            self.tab.session.write_input(report.to_vec())?;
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

    pub(super) fn reload_settings(&mut self) -> Result<(), UiError> {
        self.theme_override = None;
        self.settings = self.settings_source.load();
        self.ai_provider = (self.ai_factory)(&self.settings.config);
        let redact = self.settings.config.redact_history;
        let provider = self.ai_provider.clone();
        for tab in self.all_tabs() {
            tab.prompt.set_redaction(redact);
            tab.assistant.set_provider(provider.clone());
        }
        self.tab.notice = settings_warning(&self.settings.warnings).map(Notice::info);
        self.apply_palette();
        self.apply_font()
    }

    /// Shows `theme` until the configuration is next reloaded. The choice
    /// is not saved: `theme.name` in the configuration file is what lasts.
    pub(super) fn preview_theme(&mut self, theme: Option<Theme>) {
        if theme.is_some() {
            self.theme_override = theme;
            self.apply_palette();
        }
    }

    fn apply_palette(&mut self) {
        let palette = self.palette().clone();
        for tab in self.all_tabs() {
            tab.session.set_palette(&palette);
        }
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
            config.line_height,
            config.padding * self.scale,
        )?;
        self.fit_grid()
    }
}
