//! What the interface needs from the outside world.

use beerminal_core::config::Config;
use std::path::PathBuf;
use std::sync::Arc;

use beerminal_core::ports::{
    AiProvider, Clipboard, EventSink, FileSystem, HistoryStore, PatchWriter, RemoteHostStore,
    SessionError, SettingsSource, TerminalSession, UrlOpener,
};
use beerminal_core::screen::{CellPixels, GridSize};
use beerminal_core::theme::Palette;

/// Everything a session factory needs to start a session for a window.
pub struct SessionRequest {
    pub grid: GridSize,
    pub cell: CellPixels,
    pub config: Config,
    pub palette: Palette,
    pub sink: EventSink,
}

/// Creates the session once the window knows how big its grid is.
pub type SessionFactory =
    Box<dyn FnOnce(SessionRequest) -> Result<Box<dyn TerminalSession>, SessionError>>;

/// Opens the history storage once the configuration is known.
pub type HistoryFactory = Box<dyn FnOnce(&Config) -> Box<dyn HistoryStore>>;

/// Builds the language model provider chosen in the configuration, if any.
pub type AiFactory = Box<dyn Fn(&Config) -> Option<Arc<dyn AiProvider>>>;

/// Adapters injected by the application's composition root.
pub struct Services {
    pub settings: Box<dyn SettingsSource>,
    pub clipboard: Box<dyn Clipboard>,
    pub opener: Box<dyn UrlOpener>,
    pub files: Box<dyn FileSystem>,
    /// The user's home directory, to resolve `~` in paths.
    pub home: Option<PathBuf>,
    pub history_factory: HistoryFactory,
    /// Remembered answers about integrating remote shells.
    pub remote_hosts: Box<dyn RemoteHostStore>,
    pub ai_factory: AiFactory,
    /// Writes file changes proposed by the assistant and accepted by the user.
    pub patch_writer: Box<dyn PatchWriter>,
    pub session_factory: SessionFactory,
    /// Called once, right after the first frame reaches the screen.
    pub on_first_frame: Option<Box<dyn FnOnce()>>,
}

impl std::fmt::Debug for SessionRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SessionRequest")
            .field("grid", &self.grid)
            .field("cell", &self.cell)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Services {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Services").finish_non_exhaustive()
    }
}
