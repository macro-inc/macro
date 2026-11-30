//! The wall clock.

use chrono::{DateTime, DurationRound, TimeDelta, Utc};

use crate::domain::ports::Clock;

/// The system's clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        let now = Utc::now();
        // Stored timestamps keep milliseconds, so a time read back equals the
        // time that was written.
        now.duration_trunc(TimeDelta::milliseconds(1))
            .unwrap_or(now)
    }
}
