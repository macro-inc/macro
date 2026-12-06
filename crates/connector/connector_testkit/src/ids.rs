//! Randomness from a seed, so a failing run replays exactly.

use std::sync::{Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use connector_core::model::{ConnectionId, SessionId};
use connector_core::ports::outbound::Ids;
use rand::rngs::StdRng;
use rand::{RngCore, SeedableRng};

/// `Ids` for tests: every value comes from one seeded generator. Values are as
/// unguessable as the real adapter's in shape (session IDs carry 32 random
/// bytes); only the seed makes them repeatable.
pub struct SeededIds {
    rng: Mutex<StdRng>,
}

impl SeededIds {
    /// A generator seeded with `seed`.
    pub fn new(seed: u64) -> Self {
        SeededIds {
            rng: Mutex::new(StdRng::seed_from_u64(seed)),
        }
    }

    fn random(&self, bytes: usize) -> String {
        let mut buf = vec![0u8; bytes];
        self.rng
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .fill_bytes(&mut buf);
        URL_SAFE_NO_PAD.encode(buf)
    }
}

impl Ids for SeededIds {
    fn connection_id(&self) -> ConnectionId {
        ConnectionId(format!("conn_{}", self.random(16)))
    }

    fn session_id(&self) -> SessionId {
        SessionId(format!("sess_{}", self.random(32)))
    }

    fn token(&self, bytes: usize) -> String {
        self.random(bytes)
    }
}
