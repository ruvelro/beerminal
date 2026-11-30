//! Port for opening links with the system's default application.

use crate::links::SafeUrl;

pub trait UrlOpener {
    /// Opens `url`. Failures are not reported: there is nothing the user can do about them.
    fn open(&self, url: &SafeUrl);
}
