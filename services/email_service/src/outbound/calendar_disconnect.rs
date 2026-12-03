//! Delegates authorized inbox calendar removal to the calendar domain.

use email_core::mailbox::calendar_disconnect::InboxCalendar;
use std::sync::Arc;
use uuid::Uuid;
use {
    calendar_events_core::ports::CalendarMutationError,
    calendar_events_core::ports::CalendarMutationService,
};

pub struct CalendarDisconnect<C>(pub Arc<C>);

impl<C: CalendarMutationService> InboxCalendar for CalendarDisconnect<C> {
    async fn disconnect(&self, caller: &str, link: Uuid) -> Result<(), CalendarMutationError> {
        self.0.disconnect_calendar(caller, link).await
    }
}
