//! Renderer-agnostic model of what a terminal screen currently shows.

mod cell;
mod color;
mod geometry;
mod notice;
mod panel;
mod snapshot;
mod title;

pub use cell::{Cell, CellFlags};
pub use color::{Color, Rgb};
pub use geometry::{CellPixels, GridPoint, GridSize};
pub use notice::overlay_notice;
pub use panel::{overlay_panel, PanelLine};
pub use snapshot::{Cursor, CursorShape, MouseTracking, ScreenSnapshot, TerminalModes};
pub use title::sanitize_title;
