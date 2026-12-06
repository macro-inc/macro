//! A person's time zone from calendar_events' one answer: the default they
//! set in calendar settings, else their primary calendar's.

use calendar_events::domain::{ports::CalendarOccurrenceService, time_zone::ResolvedTimeZone};
use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::{models::TeamAgentError, owner_time_zone::PersonTimeZones};

/// [`PersonTimeZones`] over the calendar read service.
pub struct CalendarTimeZones<Calendars>(pub Calendars);

impl<Calendars: CalendarOccurrenceService> PersonTimeZones for CalendarTimeZones<Calendars> {
    async fn time_zone(
        &self,
        person: &MacroUserIdStr<'_>,
    ) -> Result<Option<ResolvedTimeZone>, TeamAgentError> {
        self.0
            .time_zone(person.as_ref())
            .await
            .map_err(TeamAgentError::Internal)
    }
}
