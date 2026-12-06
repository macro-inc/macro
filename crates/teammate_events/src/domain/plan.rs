//! The pure decision of what an emit writes, taken under the agent's head
//! row lock from what is unacked; the Postgres writer carries it out in the
//! producer's transaction.

#[cfg(test)]
mod test;

use super::policy::{Coalesce, EventPolicy};

/// At most this many unacked events per agent. At the cap, one
/// `events.overflowed` marker is written and further events are dropped
/// until the computer acks.
pub const PENDING_CAP: u32 = 2_000;

/// The agent's unacked events, as an emit sees them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unacked {
    /// How many.
    pub count: u32,
    /// The seq of the one with the new event's coalesce key, if any.
    pub same_coalesce_key: Option<u64>,
    /// Whether an `events.overflowed` marker is among them.
    pub overflowed: bool,
}

/// What an emit writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// Append the event.
    Insert,
    /// Delete the unacked event at this seq and append the new one.
    Replace(u64),
    /// Append an `events.overflowed` marker instead of the event.
    Overflow,
    /// Write nothing: a marker already says events were dropped.
    Drop,
}

/// Decide what to write for an event with `policy` given what is unacked.
/// A replacement doesn't grow the log, so it goes ahead even at the cap.
pub fn plan(policy: &EventPolicy, unacked: &Unacked) -> Plan {
    if let (Coalesce::Latest(_), Some(seq)) = (&policy.coalesce, unacked.same_coalesce_key) {
        return Plan::Replace(seq);
    }
    if unacked.count < PENDING_CAP {
        return Plan::Insert;
    }
    if unacked.overflowed {
        Plan::Drop
    } else {
        Plan::Overflow
    }
}
