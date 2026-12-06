//! Randomness from a seed, so a failing run replays exactly.

use connector_core::model::{ConnectionId, SessionId};
use connector_core::ports::outbound::Ids;

/// `Ids` for tests: every value comes from one seeded generator. Values are as
/// unguessable as the real adapter's in shape (session IDs carry at least 32
/// random bytes); only the seed makes them repeatable.
pub struct SeededIds {
    seed: u64,
}

impl SeededIds {
    /// A generator seeded with `seed`.
    pub fn new(seed: u64) -> Self {
        SeededIds { seed }
    }
}

impl Ids for SeededIds {
    fn connection_id(&self) -> ConnectionId {
        let _ = self.seed;
        todo!("SeededIds::connection_id")
    }

    fn session_id(&self) -> SessionId {
        todo!("SeededIds::session_id")
    }

    fn token(&self, bytes: usize) -> String {
        let _ = bytes;
        todo!("SeededIds::token")
    }
}
