//! Families the live stream consumes only once a service flag turns them on.
//!
//! The email family is about 50 events a second at the median and 150 in the
//! peak hour, and preview-only: while [`PUBLIC_EVENT_STREAM_EMAIL_FLAG`] is
//! off, each process' consumer leaves its topic unassigned, so the topic is
//! never fetched, fills no feed and reaches no live stream. Webhooks deliver
//! it either way. The host refreshes the switch in the background
//! (`feature_flags_core::polling`); the consumer compares its assigned topics
//! with [`StreamSwitches::enabled`] on every heartbeat tick and reassigns when
//! they differ.

#[cfg(test)]
mod test;

use macro_event_topics::{MacroEmailTopic, Topic as _};
use std::sync::atomic::{AtomicBool, Ordering};

/// Streams the email family live when on (default off).
pub const PUBLIC_EVENT_STREAM_EMAIL_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::PUBLIC_EVENT_STREAM_EMAIL;

/// The service context the stream's switches are evaluated under.
pub const STREAM_SWITCHES_CONTEXT: &str = "public-event-stream";

/// The live stream's switches, all off until set.
#[derive(Debug, Default)]
pub struct StreamSwitches {
    email: AtomicBool,
}

impl StreamSwitches {
    /// Turn the email family on or off; returns the previous value.
    pub fn set_email(&self, enabled: bool) -> bool {
        self.email.swap(enabled, Ordering::Relaxed)
    }

    /// Whether the consumer reads records of `topic`.
    pub fn consumes(&self, topic: &str) -> bool {
        topic != MacroEmailTopic::TOPIC_STR || self.email.load(Ordering::Relaxed)
    }

    /// The topics of `all` the consumer reads now, in `all`'s order.
    pub fn enabled<'a>(&self, all: &[&'a str]) -> Vec<&'a str> {
        all.iter()
            .copied()
            .filter(|topic| self.consumes(topic))
            .collect()
    }
}
