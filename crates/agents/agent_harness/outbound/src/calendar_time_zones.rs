//! A user's time zone is their calendar settings' default, else their primary calendar's.

use calendar_events::domain::ports::CalendarOccurrenceService;
use macro_user_id::user_id::MacroUserIdStr;

use agent_harness_core::ports::UserTimeZones;

/// [`UserTimeZones`] backed by the calendar read service.
pub struct CalendarTimeZones<Calendars> {
    calendars: Calendars,
}

impl<Calendars> CalendarTimeZones<Calendars> {
    /// Read time zones from `calendars`.
    pub const fn new(calendars: Calendars) -> Self {
        Self { calendars }
    }
}

impl<Calendars: CalendarOccurrenceService> UserTimeZones for CalendarTimeZones<Calendars> {
    async fn time_zone(&self, user: &MacroUserIdStr<'static>) -> Option<String> {
        self.calendars
            .time_zone(user.as_ref())
            .await
            .inspect_err(|error| {
                tracing::warn!(error=?error, "failed to resolve a user's time zone");
            })
            .ok()
            .flatten()
            .map(|zone| zone.time_zone.name().to_owned())
    }
}
