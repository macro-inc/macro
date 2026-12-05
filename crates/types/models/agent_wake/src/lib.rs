#![deny(missing_docs)]
//! An agent teammate's wake id: one run of its brain, named by its runtime
//! in [`WAKE_HEADER`] as a UUIDv7. The vault (`crates/passwords/passwords`) and
//! teammate billing (`crates/billing/teammate_billing`) read it the same way, here.
//! It is untrusted correlation: it authorizes nothing.

#[cfg(test)]
mod test;

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

/// The header a teammate's runtime names its wake in.
pub const WAKE_HEADER: &str = "x-macro-agent-session-id";

/// How old a wake id may be, by the server's clock.
pub const WAKE_PAST: TimeDelta = TimeDelta::hours(24);

/// How far ahead of the server's clock a wake id may be.
pub const WAKE_FUTURE: TimeDelta = TimeDelta::minutes(5);

/// One run of a teammate's brain: a UUIDv7 inside `[now - WAKE_PAST, now +
/// WAKE_FUTURE]` when it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WakeId(pub Uuid);

/// Why a wake id is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WakeIdError {
    /// Not a UUID, or not text.
    #[error("the wake header is not a UUID")]
    NotAUuid,
    /// A UUID, but not a v7.
    #[error("a wake id is a UUIDv7")]
    NotV7,
    /// A v7 from more than a day ago, or more than five minutes ahead.
    #[error("the wake id is too old or ahead of the server's clock")]
    OutOfWindow,
}

impl WakeId {
    /// The wake an id names, read at `now`.
    pub fn parse(text: &str, now: DateTime<Utc>) -> Result<Self, WakeIdError> {
        let id = Uuid::parse_str(text.trim()).map_err(|_| WakeIdError::NotAUuid)?;
        Self::of(id, now)
    }

    /// [`Self::parse`] for an id already a UUID.
    pub fn of(id: Uuid, now: DateTime<Utc>) -> Result<Self, WakeIdError> {
        if id.get_version_num() != 7 {
            return Err(WakeIdError::NotV7);
        }
        let (seconds, nanos) = id.get_timestamp().ok_or(WakeIdError::NotV7)?.to_unix();
        let at = i64::try_from(seconds)
            .ok()
            .and_then(|seconds| DateTime::from_timestamp(seconds, nanos))
            .ok_or(WakeIdError::OutOfWindow)?;
        if at >= now - WAKE_PAST && at <= now + WAKE_FUTURE {
            Ok(Self(id))
        } else {
            Err(WakeIdError::OutOfWindow)
        }
    }

    /// The wake a call's [`WAKE_HEADER`] value names: none when the call
    /// sends no header, an error when it sends one that names no wake.
    pub fn from_header(
        value: Option<&[u8]>,
        now: DateTime<Utc>,
    ) -> Result<Option<Self>, WakeIdError> {
        let Some(value) = value else {
            return Ok(None);
        };
        let text = std::str::from_utf8(value).map_err(|_| WakeIdError::NotAUuid)?;
        Self::parse(text, now).map(Some)
    }
}

impl std::fmt::Display for WakeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
