//! Mouse handling: selection, links, wheel and reporting to programs.

use std::ops::Range;
use std::time::Instant;

use beerminal_core::links::url_at;
use beerminal_core::mouse::{encode_mouse, wheel_as_arrows, MouseAction, MouseButton};
use beerminal_core::ports::{CellSide, ScrollRequest};
use beerminal_core::screen::{GridPoint, MouseTracking};
use winit::event::{ElementState, MouseButton as WinitButton, MouseScrollDelta};

use super::panes::PaneHit;
use super::running::Running;
use crate::error::UiError;
use crate::input::{self, ClickTracker};

const WHEEL_LINES_PER_NOTCH: f32 = 3.0;

/// What the pointer is doing.
#[derive(Debug, Default)]
pub(crate) struct MouseState {
    pub(super) position: Option<(GridPoint, CellSide)>,
    held: Option<MouseButton>,
    /// A text selection is being dragged.
    pub(super) selecting: bool,
    clicks: ClickTracker,
    /// Fractional wheel movement not yet turned into whole lines.
    pending_scroll: f32,
    /// The pointer is over the tab bar, at this column.
    bar_column: Option<u16>,
    /// The pointer is over the status bar, at this column.
    pub(super) footer_column: Option<u16>,
    /// The pointer is over another pane of the tab, or the line between two.
    pub(super) other_pane: Option<PaneHit>,
    /// The line between panes being dragged.
    dragging: Option<usize>,
    /// The link under the pointer, as last drawn: its row and columns.
    pub(super) link: Option<(u16, Range<usize>)>,
    /// While a selection is dragged past the top or bottom edge: how many
    /// lines to scroll at a time (positive towards older content) and when.
    pub(super) autoscroll: Option<(i32, Instant)>,
    /// How the pointer is drawn.
    pub(super) icon: winit::window::CursorIcon,
}

impl Running {
    /// Whether mouse events go to the program instead of selecting text.
    /// Holding Shift always selects, as in other terminals.
    pub(super) fn reports_mouse(&self) -> bool {
        self.tab.snapshot.modes.mouse != MouseTracking::Off && !self.modifiers.shift
    }

    fn report(&mut self, action: MouseAction, point: GridPoint) -> Result<(), UiError> {
        if let Some(bytes) = encode_mouse(action, point, self.modifiers, self.tab.snapshot.modes) {
            self.tab.session.write_input(bytes)?;
        }
        Ok(())
    }

    pub(crate) fn pointer_moved(&mut self, x: f64, y: f64) -> Result<(), UiError> {
        let moved = self.track_pointer(x, y);
        self.pull_selection(y);
        self.refresh_link();
        moved
    }

    /// The pointer left the window: nothing is under it any more.
    pub(crate) fn pointer_left(&mut self) {
        if !self.mouse.selecting {
            self.mouse.position = None;
            self.mouse.bar_column = None;
            self.mouse.footer_column = None;
            self.mouse.other_pane = None;
            self.refresh_link();
        }
    }

    fn track_pointer(&mut self, x: f64, y: f64) -> Result<(), UiError> {
        let window = self.window_grid();
        let (mut point, side) = self.renderer.layout().cell_at(x, y, window);
        let previous = self.mouse.position;
        self.mouse.bar_column = None;
        self.mouse.footer_column = None;
        self.mouse.other_pane = None;
        let held = self.mouse.selecting || self.mouse.dragging.is_some();
        if self.footer_visible() && point.row + 1 >= window.rows && !held {
            self.mouse.footer_column = Some(point.col);
            self.mouse.position = None;
            return Ok(());
        }
        if self.bar_visible() {
            // A selection being dragged keeps going when it reaches the bar.
            if point.row == 0 && !held {
                self.mouse.bar_column = Some(point.col);
                self.mouse.position = None;
                return Ok(());
            }
            point.row = point.row.saturating_sub(1);
        }
        // A selection dragged onto the status bar stays on the last row.
        point.row = point.row.min(self.grid.rows.saturating_sub(1));
        if let Some(divider) = self.mouse.dragging {
            return self.drag_divider(divider, point);
        }
        let point = match self.pane_at(point, self.mouse.selecting) {
            PaneHit::Focused(point) => point,
            elsewhere => {
                self.mouse.other_pane = Some(elsewhere);
                self.mouse.position = None;
                return Ok(());
            }
        };
        self.mouse.position = Some((point, side));
        if previous == Some((point, side)) {
            return Ok(());
        }
        if self.mouse.selecting {
            self.tab.session.extend_selection(point, side);
            self.request_redraw();
        } else if self.reports_mouse() && previous.map(|(cell, _)| cell) != Some(point) {
            let action = self.mouse.held.map_or(MouseAction::Move, MouseAction::Drag);
            self.report(action, point)?;
        }
        Ok(())
    }

    pub(crate) fn mouse_button(
        &mut self,
        state: ElementState,
        button: WinitButton,
    ) -> Result<(), UiError> {
        let Some(button) = input::mouse_button(button) else {
            return Ok(());
        };
        if let Some(column) = self.mouse.bar_column {
            let pressed = state == ElementState::Pressed;
            return match button {
                MouseButton::Left if pressed => self.click_tab_bar(column, false),
                MouseButton::Middle if pressed => self.click_tab_bar(column, true),
                _ => Ok(()),
            };
        }
        if let Some(column) = self.mouse.footer_column {
            return match button {
                MouseButton::Left if state == ElementState::Pressed => {
                    self.click_status_bar(column)
                }
                _ => Ok(()),
            };
        }
        if self.mouse.dragging.is_some() {
            if state == ElementState::Released {
                self.mouse.dragging = None;
            }
            return Ok(());
        }
        if let Some(hit) = self.mouse.other_pane {
            match (hit, button, state) {
                // A click on another pane only gives it the keyboard.
                (PaneHit::Other(id), MouseButton::Left, ElementState::Pressed) => {
                    self.focus_pane(id)?;
                }
                (PaneHit::Divider(line, _), MouseButton::Left, ElementState::Pressed) => {
                    self.mouse.dragging = Some(line);
                }
                _ => {}
            }
            return Ok(());
        }
        self.terminal_button(state, button)
    }

    /// A button event over the terminal itself.
    fn terminal_button(&mut self, state: ElementState, button: MouseButton) -> Result<(), UiError> {
        let Some((point, side)) = self.mouse.position else {
            return Ok(());
        };
        let pressed = state == ElementState::Pressed;
        self.mouse.held = pressed.then_some(button);

        if self.mouse.selecting && !pressed {
            self.mouse.selecting = false;
            self.mouse.autoscroll = None;
            self.refresh_link();
            return Ok(());
        }
        if self.reports_mouse() {
            let action =
                if pressed { MouseAction::Press(button) } else { MouseAction::Release(button) };
            return self.report(action, point);
        }
        if pressed && button == MouseButton::Left {
            self.left_press(point, side);
        }
        Ok(())
    }

    fn left_press(&mut self, point: GridPoint, side: CellSide) {
        if self.modifiers.command {
            if let Some(url) = url_at(&self.row_chars(point), usize::from(point.col)) {
                self.opener.open(&url);
            }
            return;
        }
        if self.modifiers.shift {
            self.tab.session.extend_selection(point, side);
        } else {
            let kind = self.mouse.clicks.register(Instant::now(), point);
            self.tab.session.begin_selection(point, side, kind);
        }
        self.mouse.selecting = true;
        self.refresh_link();
        self.request_redraw();
    }

    pub(crate) fn wheel(&mut self, delta: MouseScrollDelta) -> Result<(), UiError> {
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, y) => y * WHEEL_LINES_PER_NOTCH,
            MouseScrollDelta::PixelDelta(position) => {
                position.y as f32 / self.renderer.layout().cell.height
            }
        };
        self.mouse.pending_scroll += lines;
        let whole = self.mouse.pending_scroll.trunc();
        if whole == 0.0 {
            return Ok(());
        }
        self.mouse.pending_scroll -= whole;
        self.wheel_lines(whole as i32)
    }

    /// Scrolls by whole lines; positive is towards older content.
    fn wheel_lines(&mut self, lines: i32) -> Result<(), UiError> {
        if let Some(PaneHit::Other(pane)) = self.mouse.other_pane {
            // The pane under the pointer, without taking the keyboard there.
            self.scroll_pane(pane, lines);
            return Ok(());
        }
        if self.reports_mouse() {
            let Some((point, _)) = self.mouse.position else {
                return Ok(());
            };
            let action = if lines > 0 { MouseAction::WheelUp } else { MouseAction::WheelDown };
            for _ in 0..lines.unsigned_abs().min(20) {
                self.report(action, point)?;
            }
        } else if let Some(bytes) = wheel_as_arrows(lines, self.tab.snapshot.modes) {
            self.tab.session.write_input(bytes)?;
        } else {
            self.scroll(ScrollRequest::Lines(lines));
        }
        Ok(())
    }
}
