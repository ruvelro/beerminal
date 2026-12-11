//! The command palette (⌘P): snippets, connections, themes and actions.

use beerminal_core::keys::{AppCommand, Key, KeyPress, NamedKey};
use beerminal_core::palette::{Palette, PaletteItem};
use beerminal_core::screen::{PanelLine, PanelTone};
use beerminal_core::snippet::Snippet;
use beerminal_core::theme::ThemeName;

use super::keyboard::typed_text;
use super::messages::{
    palette_actions, palette_title, snippet_blank_title, PALETTE_SNIPPET, PALETTE_SSH,
    PALETTE_THEME,
};
use super::running::Running;
use crate::error::UiError;

const MAX_VISIBLE: usize = 16;
const MAX_CONNECTIONS: usize = 20;
const SSH_PREFIX: &str = "ssh ";

/// What choosing a palette entry does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PaletteCommand {
    Snippet(Snippet),
    /// Put this text on the command line, for the user to review and run.
    Line(String),
    Theme(ThemeName),
    App(AppCommand),
}

/// The palette while it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PaletteState {
    Choosing(Palette<PaletteCommand>),
    /// Asking for the blanks of a snippet, one at a time.
    Filling {
        snippet: Snippet,
        values: Vec<String>,
        input: String,
    },
}

impl PaletteState {
    /// The panel shown over the bottom rows.
    pub(super) fn lines(&self) -> Vec<PanelLine> {
        match self {
            Self::Choosing(palette) => {
                let matches = palette.matches();
                // Keep the highlighted entry in the window of visible ones.
                let first = palette.selected().saturating_sub(MAX_VISIBLE - 1);
                let mut lines: Vec<PanelLine> = matches
                    .iter()
                    .enumerate()
                    .skip(first)
                    .take(MAX_VISIBLE)
                    .rev()
                    .map(|(index, item)| PanelLine {
                        text: item.label.clone(),
                        selected: index == palette.selected(),
                        tone: PanelTone::Normal,
                    })
                    .collect();
                lines.push(PanelLine::new(palette_title(palette.query()), PanelTone::Muted));
                lines
            }
            Self::Filling { snippet, values, input } => {
                let blank = snippet.parameters().get(values.len()).copied().unwrap_or_default();
                vec![
                    PanelLine::new(snippet.fill(values), PanelTone::Normal),
                    PanelLine::new(snippet_blank_title(blank, input), PanelTone::Muted),
                ]
            }
        }
    }
}

/// What a key did to the palette.
enum Outcome {
    Stay,
    Close,
    Run(PaletteCommand),
}

impl Running {
    pub(super) fn open_palette(&mut self) {
        self.settings_panel = None;
        self.palette = Some(PaletteState::Choosing(Palette::new(self.palette_items())));
        self.request_redraw();
    }

    fn palette_items(&self) -> Vec<PaletteItem<PaletteCommand>> {
        let item = |label: String, action| PaletteItem { label, action };
        let snippets = self.settings.config.snippets.iter().map(|snippet| {
            let label = format!("{PALETTE_SNIPPET} {} — {}", snippet.name, snippet.command);
            item(label, PaletteCommand::Snippet(snippet.clone()))
        });
        let history = self.tab.prompt.history();
        let connections = history.starting_with(SSH_PREFIX).take(MAX_CONNECTIONS).map(|entry| {
            let label = format!("{PALETTE_SSH} {}", entry.command);
            item(label, PaletteCommand::Line(entry.command.clone()))
        });
        let themes = self.settings_source.theme_names().into_iter().map(|name| {
            item(format!("{PALETTE_THEME} {}", name.as_str()), PaletteCommand::Theme(name))
        });
        let actions = palette_actions(&self.settings.config.shortcuts)
            .into_iter()
            .map(|(label, command)| item(label, PaletteCommand::App(command)));
        // Connections go last: there can be many and they are found by typing.
        snippets.chain(actions).chain(themes).chain(connections).collect()
    }

    /// Lets the palette handle a key. Returns `None` when it is not open,
    /// otherwise whether the window must close.
    pub(super) fn palette_key(&mut self, press: &KeyPress) -> Result<Option<bool>, UiError> {
        let Some(state) = &mut self.palette else {
            return Ok(None);
        };
        let outcome = match state {
            PaletteState::Choosing(palette) => choosing_key(palette, press),
            PaletteState::Filling { snippet, values, input } => {
                filling_key(snippet, values, input, press)
            }
        };
        self.request_redraw();
        match outcome {
            Outcome::Stay => Ok(Some(false)),
            Outcome::Close => {
                self.palette = None;
                Ok(Some(false))
            }
            Outcome::Run(command) => {
                self.palette = None;
                self.run_palette_command(command).map(Some)
            }
        }
    }

    /// Adds composed or pasted text to the palette. Returns `false` when it is not open.
    pub(super) fn palette_text(&mut self, text: &str) -> bool {
        match &mut self.palette {
            Some(PaletteState::Choosing(palette)) => palette.insert(text),
            Some(PaletteState::Filling { input, .. }) => {
                input.extend(text.chars().filter(|ch| !ch.is_control()));
            }
            None => return false,
        }
        self.request_redraw();
        true
    }

    fn run_palette_command(&mut self, command: PaletteCommand) -> Result<bool, UiError> {
        match command {
            PaletteCommand::Snippet(snippet) if snippet.parameters().is_empty() => {
                self.put_on_line(&snippet.command)?;
            }
            PaletteCommand::Snippet(snippet) => {
                let filling =
                    PaletteState::Filling { snippet, values: Vec::new(), input: String::new() };
                self.palette = Some(filling);
            }
            PaletteCommand::Line(line) => self.put_on_line(&line)?,
            PaletteCommand::Theme(name) => {
                let theme = self.settings_source.theme(&name);
                self.preview_theme(theme);
            }
            PaletteCommand::App(command) => return self.run_command(command),
        }
        Ok(false)
    }

    /// Puts `text` on the command line without running it.
    pub(super) fn put_on_line(&mut self, text: &str) -> Result<(), UiError> {
        if !self.paste_into_editor(text) {
            self.send_paste(text)?;
        }
        Ok(())
    }
}

fn choosing_key(palette: &mut Palette<PaletteCommand>, press: &KeyPress) -> Outcome {
    match press.key {
        Key::Named(NamedKey::Escape) => return Outcome::Close,
        Key::Named(NamedKey::Enter) => {
            return palette.chosen().cloned().map_or(Outcome::Stay, Outcome::Run)
        }
        // The list is drawn upwards from the query, so "up" goes to later matches.
        Key::Named(NamedKey::Up) => palette.move_selection(1),
        Key::Named(NamedKey::Down) => palette.move_selection(-1),
        Key::Named(NamedKey::Backspace) => palette.backspace(),
        _ => {
            if let Some(text) = typed_text(press) {
                palette.insert(text);
            }
        }
    }
    Outcome::Stay
}

fn filling_key(
    snippet: &Snippet,
    values: &mut Vec<String>,
    input: &mut String,
    press: &KeyPress,
) -> Outcome {
    match press.key {
        Key::Named(NamedKey::Escape) => return Outcome::Close,
        Key::Named(NamedKey::Enter) => {
            values.push(std::mem::take(input));
            if values.len() >= snippet.parameters().len() {
                return Outcome::Run(PaletteCommand::Line(snippet.fill(values)));
            }
        }
        Key::Named(NamedKey::Backspace) => {
            input.pop();
        }
        _ => {
            if let Some(text) = typed_text(press) {
                input.extend(text.chars().filter(|ch| !ch.is_control()));
            }
        }
    }
    Outcome::Stay
}

#[cfg(test)]
mod tests {
    use super::*;
    use beerminal_core::keys::Modifiers;

    fn named(key: NamedKey) -> KeyPress {
        KeyPress { key: Key::Named(key), modifiers: Modifiers::NONE, text: None }
    }

    fn typed(ch: char) -> KeyPress {
        KeyPress { key: Key::Char(ch), modifiers: Modifiers::NONE, text: Some(ch.to_string()) }
    }

    #[test]
    fn typing_narrows_and_enter_chooses() {
        let items = vec![
            PaletteItem {
                label: "Nueva pestaña".to_owned(),
                action: PaletteCommand::App(AppCommand::NewTab),
            },
            PaletteItem {
                label: "SSH: ssh web1".to_owned(),
                action: PaletteCommand::Line("ssh web1".to_owned()),
            },
        ];
        let mut palette = Palette::new(items);
        assert!(matches!(choosing_key(&mut palette, &typed('w')), Outcome::Stay));
        assert!(matches!(choosing_key(&mut palette, &typed('e')), Outcome::Stay));
        let Outcome::Run(command) = choosing_key(&mut palette, &named(NamedKey::Enter)) else {
            panic!("enter chooses the match");
        };
        assert_eq!(command, PaletteCommand::Line("ssh web1".to_owned()));
        assert!(matches!(choosing_key(&mut palette, &named(NamedKey::Escape)), Outcome::Close));

        let state = PaletteState::Choosing(palette);
        let lines = state.lines();
        assert_eq!(lines.len(), 2, "the match and the query line");
        assert!(lines[0].selected && lines[0].text.contains("web1"));
    }

    #[test]
    fn a_snippet_asks_for_each_blank_and_ends_on_the_line() {
        let snippet = Snippet::new("logs", "ssh {{host}} tail -n {{n}} app.log").unwrap();
        let (mut values, mut input) = (Vec::new(), String::new());
        for ch in "web1".chars() {
            filling_key(&snippet, &mut values, &mut input, &typed(ch));
        }
        assert!(matches!(
            filling_key(&snippet, &mut values, &mut input, &named(NamedKey::Enter)),
            Outcome::Stay
        ));
        filling_key(&snippet, &mut values, &mut input, &typed('5'));
        filling_key(&snippet, &mut values, &mut input, &typed('0'));
        filling_key(&snippet, &mut values, &mut input, &named(NamedKey::Backspace));
        let Outcome::Run(PaletteCommand::Line(line)) =
            filling_key(&snippet, &mut values, &mut input, &named(NamedKey::Enter))
        else {
            panic!("the last blank completes the snippet");
        };
        assert_eq!(line, "ssh web1 tail -n 5 app.log");
    }
}
