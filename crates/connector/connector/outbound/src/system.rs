//! The system clock and the OS random number generator.

#[cfg(test)]
mod test;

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
/// URL-safe base64 of OS random bytes.
#[derive(Debug, Default)]
pub struct OsIds;

impl Ids for OsIds {
    fn connection_id(&self) -> ConnectionId {
        ConnectionId(macro_uuid::generate_uuid_v7().to_string())
    }

    fn session_id(&self) -> SessionId {
        SessionId(format!("sess_{}", random(SESSION_ID_BYTES)))
    }

    fn token(&self, bytes: usize) -> String {
        random(bytes)
    }
}

/// `bytes` OS random bytes, URL-safe base64 without padding.
fn random(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    // The port can't return an error, and without OS randomness no ID or
    // token is safe to hand out: stop rather than continue predictably.
    getrandom::fill(&mut buf).expect("the OS random number generator failed");
    URL_SAFE_NO_PAD.encode(buf)
}
