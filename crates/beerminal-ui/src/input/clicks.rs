//! Recognition of double and triple clicks.

use std::time::{Duration, Instant};

use beerminal_core::ports::SelectionKind;
use beerminal_core::screen::GridPoint;

const MULTI_CLICK_INTERVAL: Duration = Duration::from_millis(400);

/// Counts consecutive clicks on the same cell.
#[derive(Debug, Default)]
pub(crate) struct ClickTracker {
    last: Option<(Instant, GridPoint)>,
    count: u8,
}

impl ClickTracker {
    /// Records a click and returns what it should select: a single click
    /// selects characters, a double click words and a triple click lines.
    pub(crate) fn register(&mut self, now: Instant, point: GridPoint) -> SelectionKind {
        let repeated = self.last.is_some_and(|(at, previous)| {
            previous == point && now.duration_since(at) <= MULTI_CLICK_INTERVAL
        });
        self.count = if repeated { self.count % 3 + 1 } else { 1 };
        self.last = Some((now, point));
        match self.count {
            2 => SelectionKind::Word,
            3 => SelectionKind::Line,
            _ => SelectionKind::Cell,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINT: GridPoint = GridPoint { col: 3, row: 1 };

    #[test]
    fn quick_clicks_on_one_cell_escalate_and_wrap() {
        let mut tracker = ClickTracker::default();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert_eq!(tracker.register(at(0), POINT), SelectionKind::Cell);
        assert_eq!(tracker.register(at(100), POINT), SelectionKind::Word);
        assert_eq!(tracker.register(at(200), POINT), SelectionKind::Line);
        assert_eq!(tracker.register(at(300), POINT), SelectionKind::Cell);
    }

    #[test]
    fn slow_or_distant_clicks_start_over() {
        let mut tracker = ClickTracker::default();
        let start = Instant::now();
        tracker.register(start, POINT);
        let late = start + Duration::from_millis(900);
        assert_eq!(tracker.register(late, POINT), SelectionKind::Cell);
        let elsewhere = GridPoint { col: 4, row: 1 };
        let soon = late + Duration::from_millis(50);
        assert_eq!(tracker.register(soon, elsewhere), SelectionKind::Cell);
    }
}
