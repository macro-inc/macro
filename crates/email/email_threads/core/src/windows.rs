//! A thread set read one window at a time: the Sent or Calendar view's
//! threads by their newest message, newest first.

use chrono::{DateTime, Utc};
use uuid::Uuid;

/// A thread set read a window at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowSet {
    /// Threads with a sent message out of the trash, as the Sent view lists
    /// them and `latest_outbound_message_ts` records.
    Sent,
    /// Threads with an invitation, as the Calendar view lists them.
    Calendar,
}

/// One thread of a set and the time of its newest message outside Trash and
/// Junk, or of its last update when it has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowThread {
    /// The thread.
    pub id: Uuid,
    /// Its newest message's time, or its last update's.
    pub latest_at: DateTime<Utc>,
}

/// What one window read found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetWindowRows {
    /// More threads at or after the window's start than the read takes.
    TooManyNewer,
    /// The threads the read found.
    Threads {
        /// The threads of the set holding a draft without a date, read
        /// beside the first window only.
        undated: Vec<Uuid>,
        /// The threads at or after the window's start.
        newer: Vec<Uuid>,
        /// The newest threads below it, newest first.
        window: Vec<WindowThread>,
    },
}
