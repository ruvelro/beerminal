//! Port for remembering which servers may have their shell integrated.

/// The user's standing answers to "integrate the shell of this server?".
pub trait RemoteHostStore {
    /// The remembered answer for `destination`, if the user gave one.
    fn decision(&self, destination: &str) -> Option<bool>;

    /// Remembers the answer. Failing to store it only means asking again.
    fn remember(&mut self, destination: &str, integrate: bool);
}

/// Remembers nothing, for when no storage is available: the user is asked every time.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoRemoteHosts;

impl RemoteHostStore for NoRemoteHosts {
    fn decision(&self, _destination: &str) -> Option<bool> {
        None
    }

    fn remember(&mut self, _destination: &str, _integrate: bool) {}
}
