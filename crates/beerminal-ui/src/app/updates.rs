//! Telling the user that a newer version has been published.

use std::sync::Arc;

use beerminal_core::ports::{newer_version, UpdateChecker};
use winit::event_loop::EventLoopProxy;

use super::messages::new_version;
use super::notice::Notice;
use super::running::Running;
use super::AppEvent;

/// Asks, away from the window, whether a newer version has been published,
/// and tells the window if so. Failing to find out is not worth a word.
pub(super) fn look_for_updates(checker: Arc<dyn UpdateChecker>, proxy: EventLoopProxy<AppEvent>) {
    let ask = move || {
        let latest = checker.latest_release();
        let newer = latest.and_then(|latest| newer_version(env!("CARGO_PKG_VERSION"), &latest));
        if let Some(version) = newer {
            let _ = proxy.send_event(AppEvent::NewVersion(version));
        }
    };
    // Without a thread to ask from there is simply no answer.
    let _ = std::thread::Builder::new().name("updates".to_owned()).spawn(ask);
}

impl Running {
    /// A newer version exists: says so where the user is looking.
    pub(crate) fn new_version(&mut self, version: &str) {
        let text = new_version(version, env!("CARGO_PKG_VERSION"));
        self.tab.notice = Some(Notice::info(text));
        self.request_redraw();
    }
}
