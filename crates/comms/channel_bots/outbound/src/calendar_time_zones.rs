//! Calendar-backed time zone lookup for channel bot prompts.

use std::sync::Arc;

use async_trait::async_trait;
use calendar_events::domain::ports::CalendarOccurrenceService;

use channel_bots_core::ports::UserTimeZones;

/// [`UserTimeZones`] backed by the calendar read service: a user's time zone
/// is their calendar settings' default, else their primary calendar's.
pub struct CalendarTimeZones<O> {
    calendars: Arc<O>,
}

impl<O> CalendarTimeZones<O> {
    /// Create the lookup from the calendar occurrence read service.
    pub fn new(calendars: Arc<O>) -> Self {
        Self { calendars }
    }
}

#[async_trait]
impl<O> UserTimeZones for CalendarTimeZones<O>
where
    O: CalendarOccurrenceService,
{
    async fn time_zone(&self, user_id: &str) -> Option<String> {
        self.calendars
            .time_zone(user_id)
            .await
            .inspect_err(|error| {
                tracing::warn!(error=?error, "failed to resolve a user's time zone");
            })
            .ok()
            .flatten()
            .map(|zone| zone.time_zone.name().to_owned())
    }
}
