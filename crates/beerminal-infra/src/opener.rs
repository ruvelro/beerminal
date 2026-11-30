//! Opens links with the system's default application.

use std::process::{Command, Stdio};

use beerminal_core::links::SafeUrl;
use beerminal_core::ports::UrlOpener;

const OPEN_PROGRAM: &str = "/usr/bin/open";

/// Hands URLs to macOS' `open`. The URL is passed as a single argument and
/// never through a shell, and `SafeUrl` restricts it to web and file links.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemOpener;

impl UrlOpener for SystemOpener {
    fn open(&self, url: &SafeUrl) {
        let child = Command::new(OPEN_PROGRAM)
            .arg(url.as_str())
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
