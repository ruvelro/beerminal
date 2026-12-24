//! Infrastructure adapters: configuration files, clipboard and link opening.

#![forbid(unsafe_code)]

mod atomic_write;
mod background_history;
mod bounded_files;
mod clipboard;
mod config_edit;
mod config_file;
mod files;
mod flatten;
mod keychain;
mod macos_defaults;
mod notifier;
mod opener;
mod patch_writer;
mod paths;
mod settings;
mod shell_files;
mod sqlite_history;
mod starship_config;
mod text_file;
mod theme_file;
mod theme_import;
mod theme_library;
mod window_state;

pub use background_history::BackgroundHistory;
pub use bounded_files::BoundedFileSystem;
pub use clipboard::SystemClipboard;
pub use config_file::is_executable_file;
pub use files::LocalFileSystem;
pub use keychain::KeychainSecrets;
pub use macos_defaults::enable_key_repeat;
pub use notifier::SystemNotifier;
pub use opener::SystemOpener;
pub use patch_writer::BackedUpWriter;
pub use paths::{ConfigPaths, DataPaths};
pub use settings::FileSettings;
pub use shell_files::install_files;
pub use sqlite_history::SqliteHistory;
pub use starship_config::starship_without;
pub use window_state::FileWindowState;
