//! User configuration: values, defaults and validation.

mod apply;
mod settings;
mod value;

pub use settings::{AiProviderKind, Config, RemotePolicy};
pub use value::{ConfigError, ConfigValue};
