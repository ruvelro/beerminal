//! Port for telling the user something while they are looking elsewhere.

pub trait Notifier {
    /// Shows a system notification. Failures are not reported: a missed
    /// notification is not worth interrupting anything for.
    fn notify(&self, title: &str, body: &str);

    /// Plays the system's alert sound: a program rang the terminal bell.
    fn bell(&self);
}

/// For when notifications are not available.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoNotifier;

impl Notifier for NoNotifier {
    fn notify(&self, _title: &str, _body: &str) {}

    fn bell(&self) {}
}
