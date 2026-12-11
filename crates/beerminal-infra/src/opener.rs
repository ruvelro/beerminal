//! Opens links with the system's default application.

use std::process::{Command, Stdio};

use beerminal_core::links::SafeUrl;
use beerminal_core::ports::UrlOpener;

const OPEN_PROGRAM: &str = "/usr/bin/open";
/// Shows the file in the Finder instead of opening it.
const REVEAL_FLAG: &str = "-R";

/// Hands URLs to macOS' `open`, as a single argument and never through a
/// shell. Web links open in the browser. File links are only revealed in
/// the Finder: opening one would run it if it is a script or an application,
/// and the link may come from the output of any program.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemOpener;

impl UrlOpener for SystemOpener {
    fn open(&self, url: &SafeUrl) {
        let Some(arguments) = open_arguments(url) else {
            return;
        };
        let child = Command::new(OPEN_PROGRAM)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = child {
            // Reap the helper in the background so it does not linger as a zombie.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

/// What to pass to `open` for `url`; `None` if it must not be opened at all
/// (a file link that does not name an absolute path on this machine).
fn open_arguments(url: &SafeUrl) -> Option<Vec<String>> {
    if !url.as_str().starts_with("file://") {
        return Some(vec![url.as_str().to_owned()]);
    }
    // The path is absolute, so it cannot be taken for an option.
    url.local_path().map(|path| vec![REVEAL_FLAG.to_owned(), path])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(raw: &str) -> Option<Vec<String>> {
        SafeUrl::parse(raw).and_then(|url| open_arguments(&url))
    }

    #[test]
    fn web_links_are_opened_as_they_are() {
        assert_eq!(
            arguments("https://example.com/a?b=1"),
            Some(vec!["https://example.com/a?b=1".to_owned()])
        );
    }

    #[test]
    fn file_links_are_revealed_and_never_opened() {
        assert_eq!(
            arguments("file:///tmp/instalar.command"),
            Some(vec!["-R".to_owned(), "/tmp/instalar.command".to_owned()])
        );
        assert_eq!(arguments("file://otro-host/tmp/x"), None);
        assert_eq!(arguments("file://-a/Calculator"), None);
    }
}
