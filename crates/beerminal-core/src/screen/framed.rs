//! The whole window's rows: the terminal with the bars above and below it.

use super::cell::Cell;
use super::geometry::{GridPoint, GridSize};
use super::snapshot::ScreenSnapshot;

impl ScreenSnapshot {
    /// Fills `out` with this snapshot between an optional `header` row
    /// above it and an optional `footer` row below it, shifting the cursor
    /// and the command blocks down when there is a header.
    pub fn framed(
        &self,
        header: Option<&[Cell]>,
        footer: Option<&[Cell]>,
        out: &mut ScreenSnapshot,
    ) {
        let size = self.size();
        let shift = u16::from(header.is_some());
        let rows = size.rows.saturating_add(shift).saturating_add(u16::from(footer.is_some()));
        out.reset(GridSize::new(size.cols, rows));
        let mut put_row = |row: u16, cells: &[Cell]| {
            for (col, cell) in (0..size.cols).zip(cells) {
                out.set(GridPoint { col, row }, *cell);
            }
        };
        if let Some(header) = header {
            put_row(0, header);
        }
        for row in 0..size.rows {
            put_row(row + shift, self.row(row));
        }
        if let Some(footer) = footer {
            put_row(size.rows + shift, footer);
        }
        out.modes = self.modes;
        out.cursor = self.cursor.map(|mut cursor| {
            cursor.point.row += shift;
            cursor
        });
        out.block_spans = self
            .block_spans
            .iter()
            .map(|span| {
                let mut span = *span;
                span.first_row += shift;
                span.last_row += shift;
                span
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{BlockSpan, BlockStatus};
    use crate::screen::{Cursor, CursorShape};

    #[test]
    fn the_terminal_is_placed_under_the_header() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(4, 2));
        let origin = GridPoint { col: 0, row: 0 };
        snapshot.set(origin, Cell { ch: 'x', ..Cell::BLANK });
        snapshot.cursor =
            Some(Cursor { point: GridPoint { col: 1, row: 1 }, shape: CursorShape::Block });
        snapshot.block_spans =
            vec![BlockSpan { first_row: 0, last_row: 1, col: 0, status: BlockStatus::Failed }];
        let header = vec![Cell { ch: 'T', ..Cell::BLANK }; 4];
        let mut frame = ScreenSnapshot::new(GridSize::new(2, 1));
        snapshot.framed(Some(&header), None, &mut frame);

        assert_eq!(frame.size(), GridSize { cols: 4, rows: 3 });
        assert_eq!(frame.row(0)[0].ch, 'T');
        assert_eq!(frame.row(1)[0].ch, 'x');
        assert_eq!(frame.cursor.unwrap().point, GridPoint { col: 1, row: 2 });
        assert_eq!((frame.block_spans[0].first_row, frame.block_spans[0].last_row), (1, 2));

        let footer = vec![Cell { ch: 'F', ..Cell::BLANK }; 4];
        snapshot.framed(Some(&header), Some(&footer), &mut frame);
        assert_eq!(frame.size(), GridSize { cols: 4, rows: 4 });
        assert_eq!((frame.row(1)[0].ch, frame.row(3)[0].ch), ('x', 'F'));
        snapshot.framed(None, Some(&footer), &mut frame);
        assert_eq!((frame.row(0)[0].ch, frame.row(2)[0].ch), ('x', 'F'));
        assert_eq!(frame.cursor.unwrap().point, GridPoint { col: 1, row: 1 }, "not shifted");
    }
}
