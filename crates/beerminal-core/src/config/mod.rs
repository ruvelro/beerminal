//! User configuration: values, defaults and validation.

mod apply;
mod settings;
mod value;

pub use settings::{Config, RemotePolicy};
pub use value::{ConfigError, ConfigValue};
