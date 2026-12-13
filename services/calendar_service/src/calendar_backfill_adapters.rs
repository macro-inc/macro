//! Process-level adapters backing the calendar application services.

use calendar_events_core::ports::CalendarProviderError;
use calendar_events_outbound::google::GoogleRequestGate;
use std::cell::Cell;
use uuid::Uuid;

use crate::calendar_ratelimit::CalendarRateLimiter;

tokio::task_local! {
    // The gate is shared by concurrent deliveries and interactive mutations.
    static ADMITTED: Cell<u32>;
}

/// Count only requests admitted while polling this delivery.
pub(crate) async fn count_google_calls<T>(delivery: impl Future<Output = T>) -> (T, u32) {
    ADMITTED
        .scope(Cell::new(0), async {
            let outcome = delivery.await;
            (outcome, ADMITTED.with(Cell::get))
        })
        .await
}

fn record_admission() {
    // Interactive calls have no backfill span.
    let _ = ADMITTED.try_with(|count| count.set(count.get() + 1));
}

/// Enforces the per-inbox Google Calendar API quota before each request.
#[derive(Clone)]
pub struct RedisCalendarRequestGate {
    limiter: CalendarRateLimiter,
}

impl RedisCalendarRequestGate {
    /// Construct the gate over the process-level Redis rate limiter.
    pub fn new(limiter: CalendarRateLimiter) -> Self {
        Self { limiter }
    }
}

impl GoogleRequestGate for RedisCalendarRequestGate {
    async fn acquire(&self, email_link_id: Uuid) -> Result<(), CalendarProviderError> {
        // A refused call is not counted, so once one window has passed every
        // call admitted before the refusal has left it.
        if self.limiter.is_calendar_rate_limited(email_link_id).await {
            return Err(CalendarProviderError::deferred(
                Some(self.limiter.window()),
                "Google Calendar API rate limit reached for this inbox",
            ));
        }
        record_admission();
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[tokio::test]
    async fn admissions_are_scoped_to_each_delivery() {
        record_admission();
        let first = count_google_calls(async {
            record_admission();
            tokio::task::yield_now().await;
            record_admission();
        });
        let second = count_google_calls(async {
            record_admission();
            tokio::task::yield_now().await;
        });
        assert_eq!(tokio::join!(first, second), (((), 2), ((), 1)));
    }
}
