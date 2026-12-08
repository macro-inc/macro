use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

/// Counters that answer from memory, or fail like an unreachable Redis.
#[derive(Default)]
struct Counters {
    minute: AtomicU64,
    day: AtomicU64,
    broken: bool,
}

impl LoginCodeAttempts for Counters {
    async fn count_minute(&self, _limit_key: &str) -> anyhow::Result<u64> {
        anyhow::ensure!(!self.broken, "redis timed out");
        Ok(self.minute.fetch_add(1, Ordering::SeqCst) + 1)
    }

    async fn count_day(&self, _limit_key: &str) -> anyhow::Result<u64> {
        anyhow::ensure!(!self.broken, "redis timed out");
        Ok(self.day.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

#[tokio::test]
async fn the_minute_limit_admits_five_attempts() {
    let counters = Counters::default();
    for _ in 0..RATE_LIMIT_CONFIG.login_code.0 {
        assert_eq!(admit(&counters, "alice@example.com").await, Ok(()));
    }
    assert_eq!(
        admit(&counters, "alice@example.com").await,
        Err(Refused::Limited)
    );
}

#[tokio::test]
async fn a_spent_day_refuses() {
    let counters = Counters {
        day: AtomicU64::new(RATE_LIMIT_CONFIG.login_code_daily.0),
        ..Counters::default()
    };
    assert_eq!(
        admit(&counters, "alice@example.com").await,
        Err(Refused::Limited)
    );
}

#[tokio::test]
async fn a_counter_error_refuses() {
    let counters = Counters {
        broken: true,
        ..Counters::default()
    };
    assert_eq!(
        admit(&counters, "alice@example.com").await,
        Err(Refused::CounterUnavailable)
    );
}

/// Nothing listens on port 1: the real counters fail, and the attempt is
/// refused with a 500 rather than reaching the code check.
#[tokio::test]
async fn an_unreachable_redis_refuses() {
    let cache = MacroCache::new("redis://127.0.0.1:1");
    let refused = admit(&cache, "alice@example.com").await;
    assert_eq!(refused, Err(Refused::CounterUnavailable));
    assert_eq!(
        refused.unwrap_err().into_response().status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
}
