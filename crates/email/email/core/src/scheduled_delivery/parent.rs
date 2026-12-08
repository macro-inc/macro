//! A reply goes out after the message it answers, so the recipient's mail
//! client can file it under that message: it cannot join a message it has not
//! received yet, and the reply's threading headers name the parent's
//! Message-ID, which Gmail assigns only when it accepts the parent.

use chrono::{DateTime, Duration, Utc};

use super::DELIVERY_LEASE_SECONDS;

/// How soon a reply waiting for the message it answers is tried again.
pub const PARENT_RETRY_SECONDS: i32 = 5;

/// The scheduled send of the message a reply answers, in the reply's inbox.
#[derive(Debug, Clone)]
pub struct ParentSchedule {
    /// When the parent was due.
    pub send_time: DateTime<Utc>,
    /// Whether the provider accepted the parent.
    pub sent: bool,
    /// Stored delivery state: `ready`, `failed` or `unconfirmed`.
    pub delivery_status: String,
}

/// Whether a reply due at `reply_due` waits for its parent's send. It waits
/// only while a parent due no later than the reply is still on its way, and
/// at most one delivery lease past the parent's send time, the time its own
/// delivery may take before another worker takes it over. It never waits for
/// a parent Undo cancelled (its schedule is gone), one that failed, or one
/// whose send is unconfirmed: those keep today's behavior.
pub fn waits_for_parent(
    parent: Option<&ParentSchedule>,
    reply_due: DateTime<Utc>,
    now: DateTime<Utc>,
) -> bool {
    parent.is_some_and(|parent| {
        !parent.sent
            && parent.delivery_status == "ready"
            && parent.send_time <= reply_due
            && now < parent.send_time + Duration::seconds(DELIVERY_LEASE_SECONDS.into())
    })
}

#[cfg(test)]
mod test;
