//! What the log stores and returns.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::event::TeammateEvent;

/// The longest dedupe key, in bytes.
pub const MAX_DEDUPE_KEY_BYTES: usize = 512;

/// The producer's idempotency key for one event, unique per agent: a
/// retried emit with the same key stores nothing new. Built from ids, e.g.
/// `message.posted:<message id>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedupeKey(String);

/// A dedupe key that is empty or longer than [`MAX_DEDUPE_KEY_BYTES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a dedupe key is 1 to {MAX_DEDUPE_KEY_BYTES} bytes")]
pub struct InvalidDedupeKey;

impl DedupeKey {
    /// Check `key`'s length.
    pub fn new(key: impl Into<String>) -> Result<Self, InvalidDedupeKey> {
        let key = key.into();
        if key.is_empty() || key.len() > MAX_DEDUPE_KEY_BYTES {
            return Err(InvalidDedupeKey);
        }
        Ok(Self(key))
    }

    /// The key.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One event as the agent's computer reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LoggedEvent {
    /// UUIDv7: what the guest dedupes redelivered events by.
    pub id: Uuid,
    /// Its place in the agent's log; increases in commit order.
    pub seq: u64,
    /// The kind and its payload.
    #[serde(flatten)]
    pub event: TeammateEvent,
    /// The producer's W3C trace context, so handling it joins that trace.
    pub traceparent: Option<String>,
    /// When it was emitted.
    pub occurred_at: DateTime<Utc>,
}

/// What an emit did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Emitted {
    /// Appended at `seq`.
    Inserted {
        /// Its seq.
        seq: u64,
    },
    /// Appended at `seq`, replacing the unacked event at `replaced`.
    Coalesced {
        /// Its seq.
        seq: u64,
        /// The replaced event's seq.
        replaced: u64,
    },
    /// An event with the same dedupe key is already logged.
    Duplicate,
    /// The log was full: an `events.overflowed` marker was appended at
    /// `seq` instead.
    Overflowed {
        /// The marker's seq.
        seq: u64,
    },
    /// The log was full and already says so; nothing was written.
    Dropped,
}
