//! Port for a running terminal session (a shell attached to an emulated screen).

use std::sync::Arc;

use crate::screen::{CellPixels, GridPoint, GridSize, ScreenSnapshot};
use crate::shell::ShellEvent;
use crate::theme::Palette;

/// Something that happened in a session and that the interface may need to react to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// The visible content changed and should be redrawn.
    ContentChanged,
    /// The program asked to change the window title.
    TitleChanged(String),
    /// The program rang the bell.
    Bell,
    /// The shell process ended; the session is no longer usable.
    Exited,
    /// The integrated shell reported a change of state.
    Shell(Box<ShellEvent>),
}

/// Callback through which a session reports events. Called from background threads.
pub type EventSink = Arc<dyn Fn(SessionEvent) + Send + Sync>;

/// A request to move the visible region through the scrollback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollRequest {
    /// Positive values scroll towards older content.
    Lines(i32),
    PageUp,
    PageDown,
    Bottom,
}

/// Which way a text search moves from the current match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindDirection {
    /// Towards the beginning of the output.
    Older,
    /// Towards the end of the output.
    Newer,
}

/// How much a selection grabs around the position where it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionKind {
    /// Character by character.
    Cell,
    /// Whole words.
    Word,
    /// Whole lines.
    Line,
}

/// Which half of a cell the pointer is on; decides whether the cell is included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellSide {
    Left,
    Right,
}

/// Failure to start or talk to a session.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("could not start the shell: {0}")]
    Spawn(String),
    #[error("the session is closed")]
    Closed,
}

/// A live terminal session.
pub trait TerminalSession {
    /// Sends bytes to the program as if typed by the user.
    fn write_input(&self, bytes: Vec<u8>) -> Result<(), SessionError>;

    /// Informs the session that the visible grid changed size.
    fn resize(&self, size: GridSize, cell: CellPixels) -> Result<(), SessionError>;

    /// Moves the visible region through the scrollback.
    fn scroll(&self, request: ScrollRequest);

    /// Copies the visible content into `snapshot`, reusing its allocation.
    fn snapshot(&self, snapshot: &mut ScreenSnapshot);

    /// Starts a new selection at `point`, replacing any previous one.
    fn begin_selection(&self, point: GridPoint, side: CellSide, kind: SelectionKind);

    /// Moves the end of the current selection to `point`.
    fn extend_selection(&self, point: GridPoint, side: CellSide);

    fn clear_selection(&self);

    /// The selected text, or `None` if nothing is selected.
    fn selection_text(&self) -> Option<String>;

    /// Looks for `text` in the output, scrollback included, starting from
    /// the current selection (or the visible screen) and wrapping around.
    /// The match becomes the selection and is scrolled into view. Returns
    /// whether anything was found. Letter case matters only if `text` has
    /// capital letters.
    fn find(&self, text: &str, direction: FindDirection) -> bool;

    /// Answers the shell's pending request to integrate a remote shell (see
    /// `ShellEvent::RemoteRequested`). Without a pending request it does nothing.
    fn answer_remote(&self, integrate: bool) -> Result<(), SessionError>;

    /// The output of the command block `block_id`, as much as is still
    /// available; `None` if it is not known where the block is.
    fn block_output(&self, block_id: u64) -> Option<String>;

    /// Tells the session which colors to report to programs that ask for them.
    fn set_palette(&self, palette: &Palette);
}
