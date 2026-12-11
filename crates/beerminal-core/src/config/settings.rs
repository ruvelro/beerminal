//! The effective configuration.

use crate::keys::Shortcuts;
use crate::snippet::Snippet;
use crate::theme::{Appearance, ThemeName, DEFAULT_DARK_THEME, DEFAULT_LIGHT_THEME};

/// The service that diagnoses failed commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiProviderKind {
    /// The feature is off.
    None,
    Anthropic,
    /// Any service with an OpenAI-compatible chat API.
    OpenAi,
    /// A model running on this machine with Ollama.
    Ollama,
    /// Any model through OpenRouter, with a key from the Keychain or from signing in.
    OpenRouter,
    /// The user's ChatGPT plan, after signing in with ChatGPT.
    ChatGpt,
}

/// What to do when the shell connects to a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemotePolicy {
    /// Ask the first time for each server and remember the answer.
    Ask,
    Always,
    Never,
}

/// Every user-tunable setting, always holding a valid value.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub font_family: String,
    /// Font size in logical points.
    pub font_size: f32,
    /// Height of a row, as a multiple of the font size.
    pub line_height: f32,
    /// Space between the window edge and the grid, in logical points.
    pub padding: f32,
    pub scrollback_lines: usize,
    /// Modules left out of a Starship prompt, by their name there.
    pub prompt_hidden_modules: Vec<String>,
    /// Empty rows left between a command line and what it prints.
    pub lines_before_output: u16,
    /// Empty rows left between the output of a command and the next prompt.
    pub lines_after_output: u16,
    /// Theme used when the system appearance is not followed.
    pub theme: ThemeName,
    pub follow_system_appearance: bool,
    pub dark_theme: ThemeName,
    pub light_theme: ThemeName,
    /// Ask before pasting text with several lines or control characters.
    pub confirm_paste: bool,
    /// Shell to run instead of the user's login shell (absolute path).
    pub shell: Option<String>,
    /// Load Beerminal's shell integration (command blocks, exit codes).
    pub shell_integration: bool,
    /// Edit the command line in Beerminal (history, highlighting) instead of in the shell.
    pub editor: bool,
    /// Mask secrets in commands before saving them to the history.
    pub redact_history: bool,
    /// How many commands to keep per host.
    pub history_entries: usize,
    /// Whether to integrate the shell of servers reached with `ssh`.
    pub ssh_integration: RemotePolicy,
    /// Who diagnoses failed commands, if anyone.
    pub ai_provider: AiProviderKind,
    /// Model to ask for; `None` uses the provider's default.
    pub ai_model: Option<String>,
    /// Where the provider is reached; `None` uses its usual address.
    pub ai_endpoint: Option<String>,
    /// Diagnose every failed command without waiting to be asked.
    pub ai_automatic: bool,
    /// Commands that take at least this many seconds notify when they end
    /// and nobody is looking; 0 turns notifications off.
    pub notify_after_seconds: u32,
    /// Play the system's alert sound when a program rings the bell.
    pub bell_sound: bool,
    /// Reopen the tabs that were open when the window was last closed.
    pub restore_session: bool,
    /// Ask, at launch, whether a newer version has been published.
    pub check_updates: bool,
    /// Show the tab bar even with a single tab, to have its buttons at hand.
    pub tab_bar_always: bool,
    /// Show the row at the bottom with the AI's state, shortcuts and the
    /// last command's result.
    pub status_bar: bool,
    /// Saved command lines, offered in the command palette.
    pub snippets: Vec<Snippet>,
    /// The keyboard shortcuts, with the user's changes.
    pub shortcuts: Shortcuts,
}

impl Config {
    pub const MIN_FONT_SIZE: f32 = 6.0;
    pub const MAX_FONT_SIZE: f32 = 72.0;
    pub const MIN_LINE_HEIGHT: f32 = 1.0;
    pub const MAX_LINE_HEIGHT: f32 = 2.0;
    pub const MAX_PADDING: f32 = 64.0;
    pub const MAX_BLOCK_SPACING: u16 = 3;
    pub const MAX_HIDDEN_MODULES: usize = 30;
    pub const MAX_SCROLLBACK_LINES: usize = 100_000;
    pub const MAX_HISTORY_ENTRIES: usize = 1_000_000;
    pub const MAX_NOTIFY_SECONDS: u32 = 86_400;
    pub const MAX_SNIPPETS: usize = 200;

    /// Name of the theme to show for the given system appearance.
    #[must_use]
    pub fn theme_for(&self, appearance: Appearance) -> &ThemeName {
        match (self.follow_system_appearance, appearance) {
            (false, _) => &self.theme,
            (true, Appearance::Dark) => &self.dark_theme,
            (true, Appearance::Light) => &self.light_theme,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            font_family: "Menlo".to_owned(),
            font_size: 14.0,
            line_height: 1.2,
            padding: 8.0,
            // Each line costs a full row of cells (about 3 KB at 110 columns),
            // per tab: see SPEC section 2.
            scrollback_lines: 5_000,
            prompt_hidden_modules: Vec::new(),
            lines_before_output: 1,
            lines_after_output: 1,
            theme: ThemeName::from_builtin(DEFAULT_DARK_THEME),
            follow_system_appearance: false,
            dark_theme: ThemeName::from_builtin(DEFAULT_DARK_THEME),
            light_theme: ThemeName::from_builtin(DEFAULT_LIGHT_THEME),
            confirm_paste: true,
            shell: None,
            shell_integration: true,
            editor: true,
            redact_history: true,
            history_entries: 20_000,
            ssh_integration: RemotePolicy::Ask,
            ai_provider: AiProviderKind::None,
            ai_model: None,
            ai_endpoint: None,
            ai_automatic: false,
            notify_after_seconds: 10,
            bell_sound: true,
            restore_session: true,
            check_updates: false,
            tab_bar_always: true,
            status_bar: true,
            snippets: Vec::new(),
            shortcuts: Shortcuts::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_use_the_builtin_theme_names() {
        let config = Config::default();
        assert_eq!(config.theme.as_str(), DEFAULT_DARK_THEME);
        assert_eq!(config.light_theme.as_str(), DEFAULT_LIGHT_THEME);
    }

    #[test]
    fn appearance_only_matters_when_following_the_system() {
        let mut config = Config::default();
        assert_eq!(config.theme_for(Appearance::Light).as_str(), DEFAULT_DARK_THEME);
        config.follow_system_appearance = true;
        assert_eq!(config.theme_for(Appearance::Light).as_str(), DEFAULT_LIGHT_THEME);
        assert_eq!(config.theme_for(Appearance::Dark).as_str(), DEFAULT_DARK_THEME);
    }
}
