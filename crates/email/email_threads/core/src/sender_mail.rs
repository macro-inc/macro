//! One sender's mail: the newest messages an address sent to some inboxes.

use chrono::{DateTime, Utc};
use uuid::Uuid;

/// One message received from a sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceivedMessage {
    /// The message's thread.
    pub thread_id: Uuid,
    /// When it was received, or stored when it carries no date.
    pub received_at: DateTime<Utc>,
}
