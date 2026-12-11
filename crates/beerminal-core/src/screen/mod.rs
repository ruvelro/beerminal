//! Renderer-agnostic model of what a terminal screen currently shows.

mod cell;
mod color;
mod framed;
mod geometry;
mod notice;
mod pane_tree;
mod panel;
mod panes;
mod snapshot;
mod status_bar;
mod tab_bar;
mod title;

pub use cell::{Cell, CellFlags};
pub use color::{Color, Rgb};
pub use geometry::{CellPixels, GridPoint, GridSize};
pub use notice::overlay_notice;
pub use pane_tree::{can_halve, halves, Divider, PaneSplit, PaneTree, EVEN_SPLIT};
pub use panel::{overlay_panel, wrap_text, PanelLine, PanelTone};
pub use panes::{PaneArea, SplitDirection};
pub use snapshot::{Cursor, CursorShape, MouseTracking, ScreenSnapshot, TerminalModes};
pub use status_bar::{StatusBar, StatusSegment, StatusSide};
pub use tab_bar::{TabBar, TabBarHit, TabBarStyle, TabLabel};
pub use title::sanitize_title;
