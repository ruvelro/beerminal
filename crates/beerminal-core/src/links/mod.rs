//! Detection of links in terminal text.

mod detect;
mod url;

pub use detect::url_at;
pub use url::SafeUrl;
