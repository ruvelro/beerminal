//! Ports: the interfaces the core expects the outer layers to implement.

mod clipboard;
mod files;
mod history;
mod opener;
mod remote_hosts;
mod settings;
mod terminal;

pub use clipboard::{Clipboard, ClipboardError};
pub use files::{DirEntry, FileSystem, NoFiles};
pub use history::{HistoryError, HistoryStore, NoHistory};
pub use opener::UrlOpener;
pub use remote_hosts::{NoRemoteHosts, RemoteHostStore};
pub use settings::{Settings, SettingsSource};
pub use terminal::{
    CellSide, EventSink, ScrollRequest, SelectionKind, SessionError, SessionEvent, TerminalSession,
};
