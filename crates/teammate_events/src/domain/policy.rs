//! What each kind does once emitted: [`EventPolicy`], from
//! [`super::event::TeammateEvent::policy`].

use std::time::Duration;

/// How long rows are kept; the daily sweep that enforces it is still to
/// come.
pub const STANDARD_RETENTION: Retention = Retention {
    acked: Duration::from_secs(7 * 24 * 60 * 60),
    unacked: Duration::from_secs(30 * 24 * 60 * 60),
};

/// What a kind does once emitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventPolicy {
    /// Whether it asks for the agent's computer to wake.
    pub wakes: bool,
    /// Whether a newer event replaces an older unacked one.
    pub coalesce: Coalesce,
    /// How long it is kept.
    pub retention: Retention,
}

/// Whether a newer event replaces an older one the computer hasn't acked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Coalesce {
    /// Every event is kept.
    Never,
    /// An unacked event with the same key is replaced. An acked one is
    /// history and stays.
    Latest(String),
}

/// How long an event is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retention {
    /// After the computer acked it.
    pub acked: Duration,
    /// While unacked; then it expires into an `events.overflowed` marker.
    pub unacked: Duration,
}
