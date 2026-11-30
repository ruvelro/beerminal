//! Blocks: a command together with where its output is and how it ended.

#[allow(clippy::module_inception)]
mod block;
mod line;
mod tracker;
mod visible;

pub use block::{Block, BlockExtent, BlockStatus};
pub use line::StreamLine;
pub use tracker::BlockTracker;
pub use visible::{visible_spans, BlockSpan};
