//! Ports: the interfaces the core expects the outer layers to implement.

mod ai;
mod ai_accounts;
mod clipboard;
mod files;
mod history;
mod notifier;
mod opener;
mod patch_writer;
mod remote_hosts;
mod secrets;
mod settings;
mod terminal;
mod update;
mod window_state;

pub use ai::{AiError, AiProvider, AiRequest};
pub use ai_accounts::{AiAccounts, NoAiAccounts};
pub use clipboard::{Clipboard, ClipboardError};
pub use files::{DirEntry, FileSystem, NoFiles};
pub use history::{HistoryError, HistoryStore, NoHistory};
pub use notifier::{NoNotifier, Notifier};
pub use opener::UrlOpener;
pub use patch_writer::PatchWriter;
pub use remote_hosts::{NoRemoteHosts, RemoteHostStore};
pub use secrets::SecretStore;
pub use settings::{Settings, SettingsSource};
pub use terminal::{
    CellSide, EventSink, FindDirection, ScrollRequest, SelectionKind, SessionError, SessionEvent,
    TerminalSession,
};
pub use update::{newer_version, NoUpdates, UpdateChecker};
pub use window_state::{NoWindowState, SavedTab, WindowStateStore};
