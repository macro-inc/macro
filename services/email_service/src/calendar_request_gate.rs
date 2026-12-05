//! Per-inbox Google Calendar request gate for disconnecting an inbox's calendar.

use calendar_events_outbound::google::GoogleRequestGate;
use uuid::Uuid;
use {
    calendar_events_core::ports::CalendarProviderError,
    calendar_events_core::ports::CalendarProviderErrorKind,
};

use crate::util::redis::RedisClient;

/// Enforces the per-inbox Google Calendar API quota before each request.
#[derive(Clone)]
pub struct RedisCalendarRequestGate {
    redis: RedisClient,
}

impl RedisCalendarRequestGate {
    /// Construct the gate over the process-level Redis client.
    pub fn new(redis: RedisClient) -> Self {
        Self { redis }
    }
}

impl GoogleRequestGate for RedisCalendarRequestGate {
    async fn acquire(&self, email_link_id: Uuid) -> Result<(), CalendarProviderError> {
        if self.redis.is_calendar_rate_limited(email_link_id).await {
            return Err(CalendarProviderError::new(
                CalendarProviderErrorKind::Transient,
                "Google Calendar API rate limit reached for this inbox",
            ));
        }
        Ok(())
    }
}
