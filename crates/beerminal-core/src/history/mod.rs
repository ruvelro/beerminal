//! Command history: what was run, where, and how it ended.

mod entry;
mod list;
mod policy;
mod search;
mod service;
mod zsh_history;

pub use entry::{HistoryEntry, HostKey};
pub use list::HistoryList;
pub use policy::{command_to_store, entries_to_import};
pub use search::{format_result, search_action, HistorySearch, SearchAction, SearchOutcome};
pub use service::HistoryService;
pub use zsh_history::parse_zsh_history;
