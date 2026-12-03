//! Detection of links in terminal text.

mod detect;
mod url;

pub use detect::{link_at, underline_link_at, url_at, Link};
pub use url::SafeUrl;
