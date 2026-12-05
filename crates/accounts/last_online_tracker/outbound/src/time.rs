//! Default implementation of [SystemTime]

use chrono::{DateTime, Utc};
use last_online_tracker_core::ports::SystemTime;

/// Default implementation that returns the current UTC time
pub struct DefaultTime;

impl SystemTime for DefaultTime {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}
