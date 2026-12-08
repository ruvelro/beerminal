//! Scrolling while a selection is dragged past the top or bottom edge.

use std::time::{Duration, Instant};

use beerminal_core::ports::ScrollRequest;
use beerminal_core::screen::GridSize;

use super::running::Running;

const INTERVAL: Duration = Duration::from_millis(50);
/// The further the pointer is from the edge, the faster; up to this many lines at a time.
const MAX_LINES: i32 = 5;

impl Running {
    /// Starts, adjusts or stops the scrolling for a pointer at pixel row `y`.
    pub(super) fn pull_selection(&mut self, y: f64) {
        if !self.mouse.selecting {
            self.mouse.autoscroll = None;
            return;
        }
        let first_row = u16::from(self.bar_visible());
        // The terminal's rows end where the status bar starts.
        let window = self.window_grid();
        let above_footer = GridSize::new(
            window.cols,
            window.rows.saturating_sub(u16::from(self.footer_visible())),
        );
        let rows = self.renderer.layout().rows_outside(y, above_footer, first_row);
        self.mouse.autoscroll = match (rows.clamp(-MAX_LINES, MAX_LINES), self.mouse.autoscroll) {
            (0, _) => None,
            (lines, Some((_, due))) => Some((lines, due)),
            (lines, None) => Some((lines, Instant::now() + INTERVAL)),
        };
    }

    /// Scrolls if it is time to. Returns when the window must be woken up
    /// next; `None` while no selection is being pulled, so that an idle
    /// window keeps no timer.
    pub(crate) fn autoscroll_tick(&mut self, now: Instant) -> Option<Instant> {
        let (lines, due) = self.mouse.autoscroll?;
        if now < due {
            return Some(due);
        }
        let next = now + INTERVAL;
        self.mouse.autoscroll = Some((lines, next));
        if let Some((point, side)) = self.mouse.position {
            self.tab.session.scroll(ScrollRequest::Lines(lines));
            self.tab.session.extend_selection(point, side);
            self.request_redraw();
        }
        Some(next)
    }
}
