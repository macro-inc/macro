use calendar_event_id::CalendarEventId;
use std::{future::Future, pin::Pin, sync::Arc};

use uuid::Uuid;
use {
    calendar_events_core::calendar_color::CalendarColor,
    calendar_events_core::changes::CalendarChangeQueryService,
    calendar_events_core::changes::CalendarEventChange,
    calendar_events_core::meeting_links::MacroCallEventError,
    calendar_events_core::models::AttendeeResponseStatus,
    calendar_events_core::models::CalendarAttendeeInput,
    calendar_events_core::models::CalendarEvent, calendar_events_core::models::CalendarEventDraft,
    calendar_events_core::models::CalendarEventPatch,
    calendar_events_core::models::VisibleCalendar,
    calendar_events_core::ports::CalendarDeletionScope,
    calendar_events_core::ports::CalendarMacroCallService,
    calendar_events_core::ports::CalendarMutationError,
    calendar_events_core::ports::CalendarMutationService,
    calendar_events_core::ports::CalendarRsvpScope,
    calendar_events_core::ports::CalendarUpdateScope,
};

use crate::reads::ReadFuture;

pub(crate) type WriteFuture<'a, T, E = CalendarMutationError> =
    Pin<Box<dyn Future<Output = Result<T, E>> + Send + 'a>>;

/// Object-safe view of the calendar mutation service and the primary-pool
/// read that answers each mutation with the event's committed state.
pub(crate) trait CalendarGraphqlWrites: Send + Sync {
    fn create_event(
        &self,
        viewer: String,
        email_link_id: Option<Uuid>,
        calendar_id: Option<Uuid>,
        draft: CalendarEventDraft,
    ) -> WriteFuture<'_, CalendarEvent>;

    fn create_event_with_macro_call(
        &self,
        viewer: String,
        email_link_id: Option<Uuid>,
        calendar_id: Option<Uuid>,
        draft: CalendarEventDraft,
    ) -> WriteFuture<'_, CalendarEvent, MacroCallEventError>;

    fn update_event(
        &self,
        viewer: String,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        patch: CalendarEventPatch,
        scope: CalendarUpdateScope,
    ) -> WriteFuture<'_, CalendarEvent>;

    fn delete_event(
        &self,
        viewer: String,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        scope: CalendarDeletionScope,
    ) -> WriteFuture<'_, ()>;

    fn respond_to_event(
        &self,
        viewer: String,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        response: AttendeeResponseStatus,
        scope: CalendarRsvpScope,
        responding_email: Option<String>,
    ) -> WriteFuture<'_, CalendarEvent>;

    fn invite_guests(
        &self,
        viewer: String,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        guests: Vec<CalendarAttendeeInput>,
        scope: CalendarUpdateScope,
    ) -> WriteFuture<'_, CalendarEvent>;

    fn event_change(
        &self,
        viewer: String,
        event_id: Uuid,
    ) -> ReadFuture<'_, Option<CalendarEventChange>>;

    fn set_calendar_color(
        &self,
        viewer: String,
        calendar_id: Uuid,
        color: Option<CalendarColor>,
    ) -> WriteFuture<'_, ()>;

    fn calendar(
        &self,
        viewer: String,
        calendar_id: Uuid,
    ) -> ReadFuture<'_, Option<VisibleCalendar>>;
}

/// Type-erased calendar mutation service stored in GraphQL request data.
#[derive(Clone)]
pub struct CalendarGraphqlMutationContext {
    pub(crate) writes: Arc<dyn CalendarGraphqlWrites>,
}

impl CalendarGraphqlMutationContext {
    /// Erase `mutations`, which performs provider writes, and
    /// `committed_changes`, which must read the primary database so each
    /// mutation answers with the state its write committed.
    pub fn new<M, C>(mutations: Arc<M>, committed_changes: Arc<C>) -> Self
    where
        M: CalendarMutationService + CalendarMacroCallService,
        C: CalendarChangeQueryService,
    {
        Self {
            writes: Arc::new(ServiceWrites {
                mutations,
                committed_changes,
            }),
        }
    }
}

struct ServiceWrites<M, C> {
    mutations: Arc<M>,
    committed_changes: Arc<C>,
}

impl<M, C> CalendarGraphqlWrites for ServiceWrites<M, C>
where
    M: CalendarMutationService + CalendarMacroCallService,
    C: CalendarChangeQueryService,
{
    fn create_event(
        &self,
        viewer: String,
        email_link_id: Option<Uuid>,
        calendar_id: Option<Uuid>,
        draft: CalendarEventDraft,
    ) -> WriteFuture<'_, CalendarEvent> {
        Box::pin(async move {
            self.mutations
                .create_event(&viewer, email_link_id, calendar_id, draft)
                .await
        })
    }

    fn create_event_with_macro_call(
        &self,
        viewer: String,
        email_link_id: Option<Uuid>,
        calendar_id: Option<Uuid>,
        draft: CalendarEventDraft,
    ) -> WriteFuture<'_, CalendarEvent, MacroCallEventError> {
        Box::pin(async move {
            self.mutations
                .create_event_with_macro_call(&viewer, email_link_id, calendar_id, draft)
                .await
        })
    }

    fn update_event(
        &self,
        viewer: String,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        patch: CalendarEventPatch,
        scope: CalendarUpdateScope,
    ) -> WriteFuture<'_, CalendarEvent> {
        Box::pin(async move {
            self.mutations
                .update_event(&viewer, event_id, calendar_id, patch, scope)
                .await
        })
    }

    fn delete_event(
        &self,
        viewer: String,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        scope: CalendarDeletionScope,
    ) -> WriteFuture<'_, ()> {
        Box::pin(async move {
            self.mutations
                .delete_event(&viewer, event_id, calendar_id, scope)
                .await
        })
    }

    fn respond_to_event(
        &self,
        viewer: String,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        response: AttendeeResponseStatus,
        scope: CalendarRsvpScope,
        responding_email: Option<String>,
    ) -> WriteFuture<'_, CalendarEvent> {
        Box::pin(async move {
            self.mutations
                .respond_to_event(
                    &viewer,
                    event_id,
                    calendar_id,
                    response,
                    scope,
                    responding_email,
                )
                .await
        })
    }

    fn invite_guests(
        &self,
        viewer: String,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        guests: Vec<CalendarAttendeeInput>,
        scope: CalendarUpdateScope,
    ) -> WriteFuture<'_, CalendarEvent> {
        Box::pin(async move {
            self.mutations
                .invite_guests(&viewer, event_id, calendar_id, guests, scope)
                .await
        })
    }

    fn event_change(
        &self,
        viewer: String,
        event_id: Uuid,
    ) -> ReadFuture<'_, Option<CalendarEventChange>> {
        Box::pin(async move {
            self.committed_changes
                .event_change(&viewer, CalendarEventId::from_uuid(event_id))
                .await
        })
    }

    fn set_calendar_color(
        &self,
        viewer: String,
        calendar_id: Uuid,
        color: Option<CalendarColor>,
    ) -> WriteFuture<'_, ()> {
        Box::pin(async move {
            self.mutations
                .set_calendar_color(&viewer, calendar_id, color)
                .await
        })
    }

    fn calendar(
        &self,
        viewer: String,
        calendar_id: Uuid,
    ) -> ReadFuture<'_, Option<VisibleCalendar>> {
        Box::pin(async move { self.committed_changes.calendar(&viewer, calendar_id).await })
    }
}
