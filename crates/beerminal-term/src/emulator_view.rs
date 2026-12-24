//! What the interface reads from the emulator: the visible screen and the
//! text a command printed.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::TermMode;
use beerminal_core::block::{visible_spans, BlockTracker, StreamLine};
use beerminal_core::screen::{
    CellFlags, Cursor, GridPoint, GridSize, MouseTracking, ScreenSnapshot, TerminalModes,
};

use super::Emulator;
use crate::convert;

impl Emulator {
    /// The text of the output of block `id`, or `None` if the block is
    /// unknown or its position was lost. Lines that scrolled out of the
    /// history are simply missing from the start.
    pub(crate) fn block_output(&self, id: u64) -> Option<String> {
        let extent =
            self.trackers().flat_map(BlockTracker::blocks).find(|block| block.id == id)?.extent?;
        let grid = self.term.grid();
        let oldest = -i64::try_from(grid.history_size()).unwrap_or(0);
        let bottom = i64::try_from(self.term.screen_lines()).unwrap_or(0);
        let first = (extent.output_start.0 - self.scrolled).max(oldest);
        let end = extent.end.map_or(bottom, |end| end.0 - self.scrolled).min(bottom);
        let mut output = String::new();
        for line in first..end {
            let row = &grid[Line(i32::try_from(line).ok()?)];
            // The second cell of a wide character holds nothing of its own.
            let text: String = (0..self.term.columns())
                .map(|column| &row[Column(column)])
                .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
                .map(|cell| cell.c)
                .collect();
            // A line too long for the window goes on in the next row: it is
            // one line of text, not two.
            let wrapped = self
                .term
                .columns()
                .checked_sub(1)
                .is_some_and(|last| row[Column(last)].flags.contains(Flags::WRAPLINE));
            if wrapped {
                output.push_str(&text);
            } else {
                output.push_str(text.trim_end());
                output.push('\n');
            }
        }
        Some(output)
    }

    /// Converts a visible grid position into the emulator's coordinates.
    pub(crate) fn term_point(&self, point: GridPoint) -> Point {
        let offset = i32::try_from(self.term.grid().display_offset()).unwrap_or(i32::MAX);
        let last_column = self.term.columns().saturating_sub(1);
        Point::new(
            Line(i32::from(point.row) - offset),
            Column(usize::from(point.col).min(last_column)),
        )
    }

    pub(crate) fn snapshot(&self, snapshot: &mut ScreenSnapshot) {
        let content = self.term.renderable_content();
        let size = GridSize::new(saturate(self.term.columns()), saturate(self.term.screen_lines()));
        let offset = content.display_offset;
        snapshot.reset(size);

        let selection = content.selection;
        for indexed in content.display_iter {
            let Some(point) = visible_point(indexed.point.line.0, indexed.point.column.0, offset)
            else {
                continue;
            };
            let mut cell = convert::cell(indexed.cell);
            if selection.is_some_and(|range| range.contains(indexed.point)) {
                cell.flags.insert(CellFlags::SELECTED);
            }
            snapshot.set(point, cell);
        }

        let cursor = content.cursor;
        snapshot.cursor = convert::cursor_shape(cursor.shape).and_then(|shape| {
            let point = visible_point(cursor.point.line.0, cursor.point.column.0, offset)?;
            (point.row < size.rows).then_some(Cursor { point, shape })
        });
        snapshot.modes = modes(content.mode);
        if !self.in_alternate_screen() {
            let top = StreamLine(self.scrolled - i64::try_from(offset).unwrap_or(0));
            // Remote blocks are listed last so they draw over the local
            // command (the connection) that contains them.
            snapshot.block_spans = self
                .trackers()
                .flat_map(|tracker| visible_spans(tracker.blocks(), top, size.rows))
                .collect();
        }
    }
}

/// Maps an emulator position (negative lines are scrollback) to the visible grid.
pub(super) fn visible_point(line: i32, column: usize, display_offset: usize) -> Option<GridPoint> {
    let row = i64::from(line) + i64::try_from(display_offset).ok()?;
    Some(GridPoint { col: u16::try_from(column).ok()?, row: u16::try_from(row).ok()? })
}

fn modes(mode: TermMode) -> TerminalModes {
    TerminalModes {
        application_cursor: mode.contains(TermMode::APP_CURSOR),
        bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
        alternate_screen: mode.contains(TermMode::ALT_SCREEN),
        mouse: mouse_tracking(mode),
        sgr_mouse: mode.contains(TermMode::SGR_MOUSE),
        focus_events: mode.contains(TermMode::FOCUS_IN_OUT),
        alternate_scroll: mode.contains(TermMode::ALTERNATE_SCROLL),
    }
}

fn mouse_tracking(mode: TermMode) -> MouseTracking {
    if mode.contains(TermMode::MOUSE_MOTION) {
        MouseTracking::Motion
    } else if mode.contains(TermMode::MOUSE_DRAG) {
        MouseTracking::Drag
    } else if mode.contains(TermMode::MOUSE_REPORT_CLICK) {
        MouseTracking::Click
    } else {
        MouseTracking::Off
    }
}

fn saturate(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}
