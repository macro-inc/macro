//! The system clock and the OS random number generator.

mod forward;
#[cfg(test)]
mod test;

pub use forward::{CallbackForward, CallbackForwardError, FORWARD_KEY_MAX_LEN, ForwardedIds};

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use connector_core::model::{ConnectionId, SessionId};
use connector_core::ports::outbound::{Clock, Ids};

/// [`Clock`] on the system's wall clock, held so it never goes backwards (an
/// NTP step back repeats the last second instead).
#[derive(Debug, Default)]
pub struct SystemClock {
    latest: AtomicU64,
}

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        // A clock before 1970 reads as 0, and the latest reading wins.
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let previous = self.latest.fetch_max(now, Ordering::Relaxed);
        previous.max(now)
    }
}

/// Bytes in a session ID: a bearer capability in a URL, so well past the
/// 128 bits it must carry (a UUIDv7 has 74 random bits).
const SESSION_ID_BYTES: usize = 32;

/// [`Ids`] from the OS random number generator. Connection IDs are UUIDv7
/// (`macro_uuid`), time-ordered for storage; session IDs and tokens are
/// URL-safe base64 of OS random bytes. With a [`SessionPrefix`], every
/// session ID starts with it, and so does every OAuth `state` (which starts
/// with the session ID: `connector_core::conventions`).
#[derive(Debug, Default)]
pub struct OsIds {
    session_prefix: Option<SessionPrefix>,
}

impl OsIds {
    /// Session IDs `{prefix}sess_{random}`: tells this run's sessions apart
    /// in a shared store or log. Dev's callback forward is [`ForwardedIds`].
    pub fn with_session_prefix(prefix: SessionPrefix) -> Self {
        OsIds {
            session_prefix: Some(prefix),
        }
    }
}

impl Ids for OsIds {
    fn connection_id(&self) -> ConnectionId {
        ConnectionId(macro_uuid::generate_uuid_v7().to_string())
    }

    fn session_id(&self) -> SessionId {
        let prefix = self
            .session_prefix
            .as_ref()
            .map_or("", SessionPrefix::as_str);
        SessionId(format!("{prefix}sess_{}", random(SESSION_ID_BYTES)))
    }

    fn token(&self, bytes: usize) -> String {
        random(bytes)
    }
}

/// The longest [`SessionPrefix`].
pub const SESSION_PREFIX_MAX_LEN: usize = 32;

/// What every session ID [`OsIds`] makes starts with: 1 to
/// [`SESSION_PREFIX_MAX_LEN`] of `A-Z a-z 0-9 _ -`. Never a `.`, which ends
/// the session ID in an OAuth `state`; always safe in a URL path and query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionPrefix(String);

impl SessionPrefix {
    /// The prefix as it starts a session ID.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SessionPrefix {
    type Error = SessionPrefixError;

    fn try_from(text: String) -> Result<Self, SessionPrefixError> {
        let allowed = text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
        if text.is_empty() || text.len() > SESSION_PREFIX_MAX_LEN || !allowed {
            return Err(SessionPrefixError(text));
        }
        Ok(SessionPrefix(text))
    }
}

/// A session prefix that isn't 1 to [`SESSION_PREFIX_MAX_LEN`] of
/// `A-Z a-z 0-9 _ -`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a session prefix is 1 to {SESSION_PREFIX_MAX_LEN} of A-Z a-z 0-9 _ -, got {0:?}")]
pub struct SessionPrefixError(pub String);

/// `bytes` OS random bytes, URL-safe base64 without padding.
fn random(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    if let Err(error) = getrandom::fill(&mut buf) {
        // A deliberate abort, not a panic: `Ids` returns plain values (it
        // can't carry an error), and without OS randomness no session ID,
        // state or token is safe to hand out, on this request or any other.
        // Stop the process (and let the orchestrator replace it) rather than
        // continue predictably.
        tracing::error!(
            code = error.raw_os_error(),
            "the OS random number generator failed; aborting"
        );
        std::process::abort();
    }
    URL_SAFE_NO_PAD.encode(buf)
}
