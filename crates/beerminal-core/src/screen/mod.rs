//! Renderer-agnostic model of what a terminal screen currently shows.

mod cell;
mod color;
mod geometry;
mod notice;
mod panel;
mod snapshot;
mod tab_bar;
mod title;

pub use cell::{Cell, CellFlags};
pub use color::{Color, Rgb};
pub use geometry::{CellPixels, GridPoint, GridSize};
pub use notice::overlay_notice;
pub use panel::{overlay_panel, wrap_text, PanelLine, PanelTone};
pub use snapshot::{Cursor, CursorShape, MouseTracking, ScreenSnapshot, TerminalModes};
pub use tab_bar::{TabBar, TabBarHit, TabBarStyle, TabLabel};
pub use title::sanitize_title;
