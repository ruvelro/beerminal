//! Showing which text under the pointer is a link.

use beerminal_core::keys::Modifiers;
use beerminal_core::links::link_at;
use beerminal_core::screen::{GridPoint, SplitDirection};
use winit::window::CursorIcon;

use super::panes::PaneHit;
use super::running::Running;

impl Running {
    /// Where a link would be shown: under the pointer, unless the pointer
    /// is selecting text or belongs to the program.
    pub(super) fn link_probe(&self) -> Option<GridPoint> {
        let (point, _) = self.mouse.position?;
        (!self.mouse.selecting && !self.reports_mouse()).then_some(point)
    }

    /// Notes the link under the pointer and redraws when it changes.
    pub(super) fn refresh_link(&mut self) {
        let link = self.link_probe().and_then(|point| {
            let link = link_at(&self.row_chars(point), usize::from(point.col))?;
            Some((point.row, link.columns))
        });
        if link != self.mouse.link {
            self.mouse.link = link;
            self.request_redraw();
        }
        self.show_pointer_shape();
    }

    pub(crate) fn modifiers_changed(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.show_pointer_shape();
    }

    /// A hand over a link while Command is held: a click would open it.
    fn show_pointer_shape(&mut self) {
        let over_button =
            self.mouse.footer_column.is_some_and(|column| self.status_bar_clickable(column));
        let hand = (self.mouse.link.is_some() && self.modifiers.command) || over_button;
        let icon = match self.mouse.other_pane {
            // A line between panes can be dragged.
            Some(PaneHit::Divider(_, SplitDirection::SideBySide)) => CursorIcon::ColResize,
            Some(PaneHit::Divider(_, SplitDirection::Stacked)) => CursorIcon::RowResize,
            _ if hand => CursorIcon::Pointer,
            _ => CursorIcon::Default,
        };
        if icon != self.mouse.icon {
            self.mouse.icon = icon;
            self.gpu.window().set_cursor(icon);
        }
    }
}
