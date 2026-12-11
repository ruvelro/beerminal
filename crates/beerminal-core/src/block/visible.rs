//! Which blocks intersect the visible screen.

use super::block::{Block, BlockStatus};
use super::line::StreamLine;

/// The rows of the screen a block covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockSpan {
    pub first_row: u16,
    pub last_row: u16,
    /// The first column of the terminal the block is in: 0 unless the
    /// screen shows several side by side.
    pub col: u16,
    pub status: BlockStatus,
}

/// Returns the visible part of each block, given the stream line shown on
/// the first screen row and the number of rows.
pub fn visible_spans<'a>(
    blocks: impl Iterator<Item = &'a Block>,
    top: StreamLine,
    rows: u16,
) -> Vec<BlockSpan> {
    let bottom = top.offset(i64::from(rows));
    blocks
        .filter_map(|block| {
            let extent = block.extent?;
            // A running block extends to the bottom of the screen.
            let end = extent.end.unwrap_or(bottom).max(extent.first.offset(1));
            let first = extent.first.max(top);
            let last = end.offset(-1).min(bottom.offset(-1));
            (first <= last).then(|| BlockSpan {
                first_row: row_of(first, top),
                last_row: row_of(last, top),
                col: 0,
                status: block.status(),
            })
        })
        .collect()
}

fn row_of(line: StreamLine, top: StreamLine) -> u16 {
    u16::try_from(line.0 - top.0).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::BlockExtent;
    use crate::shell::ShellContext;
    use std::time::Duration;

    fn block(first: i64, end: Option<i64>, exit_code: Option<i32>) -> Block {
        Block {
            id: 0,
            command: String::new(),
            context: ShellContext::default(),
            extent: Some(BlockExtent {
                first: StreamLine(first),
                output_start: StreamLine(first + 1),
                end: end.map(StreamLine),
            }),
            exit_code,
            started_at: Duration::ZERO,
            duration: None,
        }
    }

    fn spans(blocks: &[Block], top: i64) -> Vec<(u16, u16)> {
        visible_spans(blocks.iter(), StreamLine(top), 10)
            .into_iter()
            .map(|span| (span.first_row, span.last_row))
            .collect()
    }

    #[test]
    fn blocks_inside_the_screen_keep_their_rows() {
        assert_eq!(spans(&[block(102, Some(105), Some(0))], 100), [(2, 4)]);
    }

    #[test]
    fn blocks_are_clipped_to_the_screen() {
        assert_eq!(spans(&[block(95, Some(103), Some(0))], 100), [(0, 2)]);
        assert_eq!(spans(&[block(108, Some(130), Some(1))], 100), [(8, 9)]);
    }

    #[test]
    fn blocks_outside_the_screen_are_skipped() {
        let blocks = [block(50, Some(60), Some(0)), block(110, Some(112), Some(0))];
        assert!(spans(&blocks, 100).is_empty());
    }

    #[test]
    fn running_blocks_reach_the_bottom_and_empty_ones_take_one_row() {
        assert_eq!(spans(&[block(104, None, None)], 100), [(4, 9)]);
        assert_eq!(spans(&[block(103, Some(103), Some(0))], 100), [(3, 3)]);
    }

    #[test]
    fn blocks_without_a_position_are_skipped() {
        let mut lost = block(102, Some(105), Some(0));
        lost.extent = None;
        assert!(spans(&[lost], 100).is_empty());
    }
}
