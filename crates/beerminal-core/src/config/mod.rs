//! User configuration: values, defaults and validation.

mod apply;
mod catalog;
mod settings;
mod value;

pub use catalog::{SettingInfo, SettingKind, SETTINGS};
pub use settings::{AiProviderKind, Config, RemotePolicy};
pub use value::{ConfigError, ConfigValue};
