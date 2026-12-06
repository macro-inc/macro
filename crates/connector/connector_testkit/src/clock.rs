//! A clock that moves only when a test says so.

use std::sync::atomic::{AtomicU64, Ordering};

use connector_core::ports::outbound::Clock;

/// 2026-12-06T00:00:00Z: where test clocks start unless told otherwise.
pub const T0: u64 = 1_796_515_200;

/// `Clock` for tests: starts where it's told and moves only on `advance` or `set`.
pub struct ManualClock {
    now: AtomicU64,
}

impl ManualClock {
    /// A clock reading `start` (Unix seconds).
    pub fn new(start: u64) -> Self {
        ManualClock {
            now: AtomicU64::new(start),
        }
    }

    /// Moves the clock forward by `secs`.
    pub fn advance(&self, secs: u64) {
        let _ = (secs, Ordering::SeqCst);
        todo!("ManualClock::advance")
    }

    /// Sets the clock to `at`.
    pub fn set(&self, at: u64) {
        let _ = at;
        todo!("ManualClock::set")
    }
}

impl Default for ManualClock {
    fn default() -> Self {
        ManualClock::new(T0)
    }
}

impl Clock for ManualClock {
    fn now(&self) -> u64 {
        let _ = &self.now;
        todo!("ManualClock::now")
    }
}
