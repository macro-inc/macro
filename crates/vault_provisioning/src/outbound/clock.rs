//! Wall-clock time through tokio.
use crate::domain::ports::Clock;
use async_trait::async_trait;
use std::time::{Duration, Instant};

/// The real clock.
pub struct SystemClock;

#[async_trait]
impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}
