//! Drawing the line being edited and its panels.

use beerminal_core::highlight::highlight;
use beerminal_core::history::format_result;
use beerminal_core::input::{overlay_editor, styled_line};
use beerminal_core::screen::{overlay_panel, PanelLine, PanelTone, ScreenSnapshot};

use super::lookup::ShellLookup;
use super::messages::{correction_hint, SEARCH_HINT, SEARCH_TITLE};
use super::prompt::{InputMode, PromptController};
use super::prompt_complete::menu_lines;
use super::prompt_keys::unix_now;
use super::prompt_offer::Offer;

impl PromptController {
    /// Draws the edited line, and the search panel if open, over `snapshot`.
    pub(crate) fn overlay(&self, snapshot: &mut ScreenSnapshot) {
        let InputMode::Editing(editing) = &self.input else {
            return;
        };
        if snapshot.modes.alternate_screen {
            return;
        }
        let history = self.history.list();
        let buffer = editing.editor.buffer();
        let lookup = ShellLookup {
            names: &self.command_names,
            files: self.files_for(editing),
            cwd: editing.cwd.as_deref(),
            home: self.home_for(editing),
            checked_paths: &editing.checked_paths,
        };
        let tokens = highlight(buffer.text(), &lookup);
        let offer = editing.offer.as_ref().filter(|_| buffer.text().is_empty());
        let from_history = editing.editor.suggestion(history).or(offer.map(Offer::line));
        let completion =
            if from_history.is_none() { self.inline_completion(editing) } else { None };
        let suggestion = from_history.or(completion.as_deref());
        let (chars, cursor) = styled_line(buffer.text(), buffer.cursor(), &tokens, suggestion);
        overlay_editor(snapshot, &chars, cursor);

        if let Some(fixed) = offer.and_then(Offer::correction) {
            // Said in words too: dimmed text alone looks like any other suggestion.
            let text = correction_hint(fixed);
            overlay_panel(
                snapshot,
                &[PanelLine { text, selected: false, tone: PanelTone::Warning }],
            );
        }
        if let Some(menu) = &editing.menu {
            overlay_panel(snapshot, &menu_lines(menu));
        }
        if let Some(search) = &editing.search {
            let now = unix_now();
            let mut lines: Vec<PanelLine> = search
                .results(history)
                .iter()
                .enumerate()
                .rev()
                .map(|(index, entry)| PanelLine {
                    text: format_result(entry, now),
                    selected: index == search.selected(),
                    tone: PanelTone::Normal,
                })
                .collect();
            let title = format!("{SEARCH_TITLE} {}▏   {SEARCH_HINT}", search.query());
            lines.push(PanelLine { text: title, selected: false, tone: PanelTone::Muted });
            overlay_panel(snapshot, &lines);
        }
    }
}
