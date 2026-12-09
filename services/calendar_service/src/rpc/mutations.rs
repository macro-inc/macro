//! Inbound RPC adapter for `calendar_service_rpc::CalendarMutations`.
//!
//! Thin adapter: checks the `calendar_sync_enabled` switch, converts RPC types
//! to `calendar_events_core` domain types, delegates to
//! [`CalendarMutationService`] / Macro call helpers, and maps domain errors to
//! [`ErrorResponse`]. All business rules and authorization stay in
//! `calendar_events_core`.

use std::sync::Arc;

use calendar_events_core::{
    calendar_color::CalendarColor as DomainCalendarColor,
    join_requests::{
        CalendarJoinRequest as DomainJoinRequest,
        CalendarJoinRequestStatus as DomainJoinRequestStatus,
    },
    meeting_links::{
        MacroCallEventError, MeetingLinkError, create_event_with_macro_call,
        update_event_with_macro_call,
    },
    models::{
        AttendeeResponseStatus as DomainResponseStatus, CalendarAttendee as DomainAttendee,
        CalendarAttendeeInput as DomainAttendeeInput, CalendarCapabilities as DomainCapabilities,
        CalendarEvent as DomainEvent, CalendarEventDraft as DomainDraft,
        CalendarEventPatch as DomainPatch, CalendarEventSourceContent as DomainSourceContent,
        CalendarProvider as DomainCalendarProvider, ConferenceChange as DomainConferenceChange,
        ConferenceProvider as DomainConferenceProvider,
        EventReminderOverride as DomainReminderOverride, EventReminders as DomainReminders,
        EventStatus as DomainEventStatus, EventTime as DomainEventTime,
        EventTransparency as DomainTransparency, EventType as DomainEventType,
        EventVisibility as DomainVisibility, GuestPolicy as DomainGuestPolicy,
        OutOfOfficeAutoDeclineMode as DomainAutoDeclineMode,
        OutOfOfficeProperties as DomainOutOfOffice, ViewerCapabilities as DomainViewerCapabilities,
        VisibleCalendar as DomainVisibleCalendar,
    },
    ports::{
        CalendarDeletionScope as DomainDeletionScope, CalendarEventDetailsReader,
        CalendarMutationError, CalendarMutationService, CalendarRsvpScope as DomainRsvpScope,
        CalendarUpdateScope as DomainUpdateScope, MeetingLinkProvider,
    },
};
use calendar_service_rpc::api::{
    AttendeeResponseStatus, CalendarAttendee, CalendarAttendeeInput, CalendarCapabilities,
    CalendarColor, CalendarDeletionScope, CalendarEvent, CalendarEventDraft, CalendarEventPatch,
    CalendarEventSourceContent, CalendarJoinRequest, CalendarJoinRequestStatus, CalendarProvider,
    CalendarRsvpScope, CalendarUpdateScope, ConferenceChange, ConferenceProvider,
    CreateEventParams, DeleteEventParams, EventReminderOverride, EventReminders, EventStatus,
    EventTime, EventTransparency, EventType, EventVisibility, GuestPolicy, InviteGuestsParams,
    MacroUserIdStr, OutOfOfficeAutoDeclineMode, OutOfOfficeProperties, RespondToEventParams,
    UpdateEventParams, ViewerCapabilities, VisibleCalendar,
};
use calendar_service_rpc::{CalendarMutations, ErrorCode, ErrorResponse};
use uuid::Uuid;

use super::sync_disabled_error;

/// Server implementation of [`CalendarMutations`] backed by the calendar
/// mutation service and meeting-link provider.
pub struct CalendarMutationsRpc<M, L> {
    calendar_sync_enabled: bool,
    mutations: Arc<M>,
    meeting_links: Arc<L>,
}

impl<M, L> CalendarMutationsRpc<M, L> {
    /// Construct the mutations RPC adapter.
    pub fn new(calendar_sync_enabled: bool, mutations: Arc<M>, meeting_links: Arc<L>) -> Self {
        Self {
            calendar_sync_enabled,
            mutations,
            meeting_links,
        }
    }

    fn require_sync_enabled(&self) -> Result<(), ErrorResponse> {
        if !self.calendar_sync_enabled {
            return Err(sync_disabled_error());
        }
        Ok(())
    }
}

impl<M, L> CalendarMutations for CalendarMutationsRpc<M, L>
where
    M: CalendarMutationService + CalendarEventDetailsReader,
    L: MeetingLinkProvider,
{
    type Error = ErrorResponse;

    #[tracing::instrument(name = "calendar.rpc.create_event", skip_all, fields(macro_call = params.macro_call))]
    async fn create_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: CreateEventParams,
    ) -> Result<CalendarEvent, ErrorResponse> {
        self.require_sync_enabled()?;
        let draft = to_domain_draft(params.draft);
        let event = if params.macro_call {
            create_event_with_macro_call(
                &*self.mutations,
                &*self.meeting_links,
                acting_user.as_ref(),
                params.email_link_id,
                params.calendar_id,
                draft,
            )
            .await
            .map_err(macro_call_error)?
            .event
        } else {
            self.mutations
                .create_event(
                    acting_user.as_ref(),
                    params.email_link_id,
                    params.calendar_id,
                    draft,
                )
                .await
                .map_err(mutation_error)?
        };
        Ok(from_domain_event(event))
    }

    #[tracing::instrument(name = "calendar.rpc.list_visible_calendars", skip_all)]
    async fn list_visible_calendars(
        &self,
        acting_user: MacroUserIdStr<'static>,
    ) -> Result<Vec<VisibleCalendar>, ErrorResponse> {
        self.require_sync_enabled()?;
        let calendars = self
            .mutations
            .list_visible_calendars(acting_user.as_ref())
            .await
            .map_err(mutation_error)?;
        Ok(calendars.into_iter().map(from_domain_calendar).collect())
    }

    #[tracing::instrument(name = "calendar.rpc.set_calendar_color", skip_all, fields(%calendar_id, cleared = color.is_none()))]
    async fn set_calendar_color(
        &self,
        acting_user: MacroUserIdStr<'static>,
        calendar_id: Uuid,
        color: Option<CalendarColor>,
    ) -> Result<(), ErrorResponse> {
        self.require_sync_enabled()?;
        let color = color
            .map(|c| {
                DomainCalendarColor::parse(c.as_str())
                    .map_err(|err| ErrorResponse::new(ErrorCode::InvalidInput, err.to_string()))
            })
            .transpose()?;
        self.mutations
            .set_calendar_color(acting_user.as_ref(), calendar_id, color)
            .await
            .map_err(mutation_error)
    }

    #[tracing::instrument(name = "calendar.rpc.update_event", skip_all, fields(event_id = %params.event_id, macro_call = params.macro_call))]
    async fn update_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: UpdateEventParams,
    ) -> Result<CalendarEvent, ErrorResponse> {
        self.require_sync_enabled()?;
        let patch = to_domain_patch(params.patch);
        let scope = to_domain_update_scope(params.scope);
        let event = if params.macro_call {
            update_event_with_macro_call(
                &*self.mutations,
                &*self.meeting_links,
                acting_user.as_ref(),
                params.event_id,
                params.calendar_id,
                patch,
                scope,
            )
            .await
            .map_err(macro_call_error)?
        } else {
            self.mutations
                .update_event(
                    acting_user.as_ref(),
                    params.event_id,
                    params.calendar_id,
                    patch,
                    scope,
                )
                .await
                .map_err(mutation_error)?
        };
        Ok(from_domain_event(event))
    }

    #[tracing::instrument(name = "calendar.rpc.delete_event", skip_all, fields(event_id = %params.event_id))]
    async fn delete_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: DeleteEventParams,
    ) -> Result<(), ErrorResponse> {
        self.require_sync_enabled()?;
        self.mutations
            .delete_event(
                acting_user.as_ref(),
                params.event_id,
                params.calendar_id,
                to_domain_deletion_scope(params.scope),
            )
            .await
            .map_err(mutation_error)
    }

    #[tracing::instrument(name = "calendar.rpc.respond_to_event", skip_all, fields(event_id = %params.event_id))]
    async fn respond_to_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: RespondToEventParams,
    ) -> Result<CalendarEvent, ErrorResponse> {
        self.require_sync_enabled()?;
        let event = self
            .mutations
            .respond_to_event(
                acting_user.as_ref(),
                params.event_id,
                params.calendar_id,
                to_domain_response_status(params.response),
                to_domain_rsvp_scope(params.scope),
                params.responding_email,
            )
            .await
            .map_err(mutation_error)?;
        Ok(from_domain_event(event))
    }

    #[tracing::instrument(name = "calendar.rpc.invite_guests", skip_all, fields(event_id = %params.event_id))]
    async fn invite_guests(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: InviteGuestsParams,
    ) -> Result<CalendarEvent, ErrorResponse> {
        self.require_sync_enabled()?;
        let guests = params
            .guests
            .into_iter()
            .map(to_domain_attendee_input)
            .collect();
        let event = self
            .mutations
            .invite_guests(
                acting_user.as_ref(),
                params.event_id,
                params.calendar_id,
                guests,
                to_domain_update_scope(params.scope),
            )
            .await
            .map_err(mutation_error)?;
        Ok(from_domain_event(event))
    }

    #[tracing::instrument(name = "calendar.rpc.copy_shared_event", skip_all, fields(%event_id))]
    async fn copy_shared_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
    ) -> Result<CalendarEvent, ErrorResponse> {
        self.require_sync_enabled()?;
        let event = self
            .mutations
            .copy_shared_event(acting_user.as_ref(), event_id, calendar_id)
            .await
            .map_err(mutation_error)?;
        Ok(from_domain_event(event))
    }

    #[tracing::instrument(name = "calendar.rpc.respond_to_join_request", skip_all, fields(%request_id, accept))]
    async fn respond_to_join_request(
        &self,
        acting_user: MacroUserIdStr<'static>,
        request_id: Uuid,
        accept: bool,
    ) -> Result<CalendarJoinRequest, ErrorResponse> {
        self.require_sync_enabled()?;
        let answered = self
            .mutations
            .respond_to_join_request(acting_user.as_ref(), request_id, accept)
            .await
            .map_err(mutation_error)?;
        Ok(from_domain_join_request(answered))
    }
}

/// Map a calendar mutation domain failure to its RPC error, matching the HTTP
/// mutation router's error taxonomy without echoing transient internal detail.
pub fn mutation_error(error: CalendarMutationError) -> ErrorResponse {
    let (code, message) = match &error {
        CalendarMutationError::NotFound => (ErrorCode::NotFound, "calendar event was not found"),
        CalendarMutationError::OccurrenceNotFound => (
            ErrorCode::OccurrenceNotFound,
            "the targeted occurrence was not found on the recurring event; the calendar was out of date and has been refreshed",
        ),
        CalendarMutationError::ReadOnly => (ErrorCode::ReadOnly, "this calendar is read-only"),
        CalendarMutationError::NoWritableCalendar => (
            ErrorCode::NoWritableCalendar,
            "no connected calendar can accept new events",
        ),
        CalendarMutationError::NotAttendee => (
            ErrorCode::NotAttendee,
            "the connected account is not an attendee of this event",
        ),
        CalendarMutationError::NotOrganizer => (
            ErrorCode::NotOrganizer,
            "Only the organizer can change guest permissions.",
        ),
        CalendarMutationError::GuestsCannotInvite => (
            ErrorCode::GuestsCannotInvite,
            "Only the organizer can invite guests to this event.",
        ),
        CalendarMutationError::GuestListHidden => (
            ErrorCode::GuestListHidden,
            "Guests cannot be added while the organizer hides the guest list.",
        ),
        CalendarMutationError::GuestsCannotModify => (
            ErrorCode::GuestsCannotModify,
            "The organizer doesn't let guests change this event.",
        ),
        CalendarMutationError::AlreadyOnCalendar => (
            ErrorCode::AlreadyOnCalendar,
            "This meeting is already on one of your calendars, so it can't be added to another one.",
        ),
        CalendarMutationError::JoinRequestOpen => (
            ErrorCode::JoinRequestOpen,
            "You've asked to join this event, so it reaches your calendar as an invitation once you're added as a guest.",
        ),
        CalendarMutationError::CopyRefused(_) => (
            ErrorCode::CopyRefused,
            "Google Calendar won't add a copy of this event to that calendar.",
        ),
        CalendarMutationError::Snapshot => (
            ErrorCode::Snapshot,
            "This is your own copy of a shared event, so answers and guests won't reach its organizer.",
        ),
        CalendarMutationError::InvalidInput(msg) => {
            return ErrorResponse::new(
                ErrorCode::InvalidInput,
                sanitize_mutation_invalid_input(msg),
            );
        }
        CalendarMutationError::ReauthRequired(_) => (
            ErrorCode::ReauthRequired,
            "calendar access must be re-authorized",
        ),
        CalendarMutationError::ProviderRejected(msg) => {
            return ErrorResponse::new(ErrorCode::ProviderRejected, msg.clone());
        }
        CalendarMutationError::Retryable(_) => {
            tracing::error!(error = ?error, "calendar rpc mutation failed transiently");
            (
                ErrorCode::Retryable,
                "the calendar mutation failed transiently; try again",
            )
        }
        CalendarMutationError::PersistFailed(_) => {
            tracing::error!(error = ?error, "calendar rpc mutation persistence failed");
            (
                ErrorCode::PersistFailed,
                "the change reached the calendar provider; refresh to see it",
            )
        }
    };
    ErrorResponse::new(code, message)
}

/// Strip supplied attendee or reminder values from validation messages so
/// untrusted meeting input never travels in gRPC status text.
fn sanitize_mutation_invalid_input(message: &str) -> String {
    if message.starts_with("invalid attendee email:") {
        "invalid attendee email".to_string()
    } else if message.starts_with("unsupported reminder method:") {
        "unsupported reminder method".to_string()
    } else {
        message.to_string()
    }
}

/// Map a Macro-call mutation error, matching `mutation_router.rs`.
pub fn macro_call_error(error: MacroCallEventError) -> ErrorResponse {
    match error {
        MacroCallEventError::Calendar(error) => mutation_error(error),
        MacroCallEventError::MeetingLink(MeetingLinkError::InvalidInput(message)) => {
            ErrorResponse::new(ErrorCode::InvalidInput, message)
        }
        MacroCallEventError::MeetingLink(error) => {
            tracing::error!(error = ?error, "calendar rpc macro call creation failed");
            ErrorResponse::new(
                ErrorCode::MacroCallFailed,
                "the Macro call for the event could not be created; the event was not saved",
            )
        }
    }
}

// RPC ↔ domain conversions

fn to_domain_update_scope(scope: CalendarUpdateScope) -> DomainUpdateScope {
    match scope {
        CalendarUpdateScope::All => DomainUpdateScope::All,
        CalendarUpdateScope::ThisEvent { recurrence_id } => {
            DomainUpdateScope::ThisEvent { recurrence_id }
        }
    }
}

fn to_domain_deletion_scope(scope: CalendarDeletionScope) -> DomainDeletionScope {
    match scope {
        CalendarDeletionScope::All => DomainDeletionScope::All,
        CalendarDeletionScope::ThisEvent { recurrence_id } => {
            DomainDeletionScope::ThisEvent { recurrence_id }
        }
        CalendarDeletionScope::ThisAndFollowing { recurrence_id } => {
            DomainDeletionScope::ThisAndFollowing { recurrence_id }
        }
    }
}

fn to_domain_rsvp_scope(scope: CalendarRsvpScope) -> DomainRsvpScope {
    match scope {
        CalendarRsvpScope::All => DomainRsvpScope::All,
        CalendarRsvpScope::ThisEvent { recurrence_id } => {
            DomainRsvpScope::ThisEvent { recurrence_id }
        }
    }
}

fn to_domain_event_time(time: EventTime) -> DomainEventTime {
    match time {
        EventTime::Timed {
            starts_at,
            ends_at,
            time_zone,
        } => DomainEventTime::Timed {
            starts_at,
            ends_at,
            time_zone,
        },
        EventTime::AllDay {
            start_date,
            end_date,
        } => DomainEventTime::AllDay {
            start_date,
            end_date,
        },
    }
}

fn from_domain_event_time(time: DomainEventTime) -> EventTime {
    match time {
        DomainEventTime::Timed {
            starts_at,
            ends_at,
            time_zone,
        } => EventTime::Timed {
            starts_at,
            ends_at,
            time_zone,
        },
        DomainEventTime::AllDay {
            start_date,
            end_date,
        } => EventTime::AllDay {
            start_date,
            end_date,
        },
    }
}

fn to_domain_visibility(v: EventVisibility) -> DomainVisibility {
    match v {
        EventVisibility::Default => DomainVisibility::Default,
        EventVisibility::Public => DomainVisibility::Public,
        EventVisibility::Private => DomainVisibility::Private,
        EventVisibility::Confidential => DomainVisibility::Confidential,
    }
}

fn from_domain_visibility(v: DomainVisibility) -> EventVisibility {
    match v {
        DomainVisibility::Default => EventVisibility::Default,
        DomainVisibility::Public => EventVisibility::Public,
        DomainVisibility::Private => EventVisibility::Private,
        DomainVisibility::Confidential => EventVisibility::Confidential,
    }
}

fn to_domain_transparency(t: EventTransparency) -> DomainTransparency {
    match t {
        EventTransparency::Opaque => DomainTransparency::Opaque,
        EventTransparency::Transparent => DomainTransparency::Transparent,
    }
}

fn from_domain_transparency(t: DomainTransparency) -> EventTransparency {
    match t {
        DomainTransparency::Opaque => EventTransparency::Opaque,
        DomainTransparency::Transparent => EventTransparency::Transparent,
    }
}

fn from_domain_event_status(s: DomainEventStatus) -> EventStatus {
    match s {
        DomainEventStatus::Confirmed => EventStatus::Confirmed,
        DomainEventStatus::Tentative => EventStatus::Tentative,
        DomainEventStatus::Cancelled => EventStatus::Cancelled,
    }
}

fn from_domain_event_type(t: DomainEventType) -> EventType {
    match t {
        DomainEventType::Default => EventType::Default,
        DomainEventType::OutOfOffice => EventType::OutOfOffice,
        DomainEventType::FocusTime => EventType::FocusTime,
        DomainEventType::WorkingLocation => EventType::WorkingLocation,
        DomainEventType::Birthday => EventType::Birthday,
        DomainEventType::FromGmail => EventType::FromGmail,
    }
}

fn to_domain_conference_change(c: ConferenceChange) -> DomainConferenceChange {
    match c {
        ConferenceChange::ProviderDefault => DomainConferenceChange::ProviderDefault,
        ConferenceChange::MicrosoftTeams => DomainConferenceChange::MicrosoftTeams,
        ConferenceChange::GoogleMeet => DomainConferenceChange::GoogleMeet,
        ConferenceChange::Removed => DomainConferenceChange::Removed,
    }
}

fn from_domain_conference_provider(p: DomainConferenceProvider) -> ConferenceProvider {
    match p {
        DomainConferenceProvider::MicrosoftTeams => ConferenceProvider::MicrosoftTeams,
        DomainConferenceProvider::GoogleMeet => ConferenceProvider::GoogleMeet,
        DomainConferenceProvider::Other => ConferenceProvider::Other,
    }
}

fn to_domain_response_status(s: AttendeeResponseStatus) -> DomainResponseStatus {
    match s {
        AttendeeResponseStatus::NeedsAction => DomainResponseStatus::NeedsAction,
        AttendeeResponseStatus::Accepted => DomainResponseStatus::Accepted,
        AttendeeResponseStatus::Declined => DomainResponseStatus::Declined,
        AttendeeResponseStatus::Tentative => DomainResponseStatus::Tentative,
    }
}

fn from_domain_response_status(s: DomainResponseStatus) -> AttendeeResponseStatus {
    match s {
        DomainResponseStatus::NeedsAction => AttendeeResponseStatus::NeedsAction,
        DomainResponseStatus::Accepted => AttendeeResponseStatus::Accepted,
        DomainResponseStatus::Declined => AttendeeResponseStatus::Declined,
        DomainResponseStatus::Tentative => AttendeeResponseStatus::Tentative,
    }
}

fn to_domain_reminders(r: EventReminders) -> DomainReminders {
    DomainReminders {
        use_default: r.use_default,
        overrides: r
            .overrides
            .into_iter()
            .map(|o| DomainReminderOverride {
                method: o.method,
                minutes: o.minutes,
            })
            .collect(),
    }
}

fn from_domain_reminders(r: DomainReminders) -> EventReminders {
    EventReminders {
        use_default: r.use_default,
        overrides: r
            .overrides
            .into_iter()
            .map(from_domain_reminder_override)
            .collect(),
    }
}

fn from_domain_reminder_override(o: DomainReminderOverride) -> EventReminderOverride {
    EventReminderOverride {
        method: o.method,
        minutes: o.minutes,
    }
}

fn to_domain_out_of_office(o: OutOfOfficeProperties) -> DomainOutOfOffice {
    DomainOutOfOffice {
        auto_decline_mode: match o.auto_decline_mode {
            OutOfOfficeAutoDeclineMode::DeclineNone => DomainAutoDeclineMode::DeclineNone,
            OutOfOfficeAutoDeclineMode::DeclineAllConflictingInvitations => {
                DomainAutoDeclineMode::DeclineAllConflictingInvitations
            }
            OutOfOfficeAutoDeclineMode::DeclineOnlyNewConflictingInvitations => {
                DomainAutoDeclineMode::DeclineOnlyNewConflictingInvitations
            }
        },
        decline_message: o.decline_message,
    }
}

fn to_domain_guest_policy(p: GuestPolicy) -> DomainGuestPolicy {
    DomainGuestPolicy {
        can_modify: p.can_modify,
        can_invite_others: p.can_invite_others,
        can_see_other_guests: p.can_see_other_guests,
    }
}

fn from_domain_guest_policy(p: DomainGuestPolicy) -> GuestPolicy {
    GuestPolicy {
        can_modify: p.can_modify,
        can_invite_others: p.can_invite_others,
        can_see_other_guests: p.can_see_other_guests,
    }
}

fn to_domain_attendee_input(a: CalendarAttendeeInput) -> DomainAttendeeInput {
    DomainAttendeeInput {
        email: a.email,
        is_optional: a.is_optional,
        response_status: a.response_status.map(to_domain_response_status),
    }
}

fn to_domain_draft(d: CalendarEventDraft) -> DomainDraft {
    DomainDraft {
        idempotency_key: d.idempotency_key,
        title: d.title,
        description: d.description,
        location: d.location,
        time: to_domain_event_time(d.time),
        attendees: d
            .attendees
            .into_iter()
            .map(to_domain_attendee_input)
            .collect(),
        recurrence_lines: d.recurrence_lines,
        visibility: d.visibility.map(to_domain_visibility),
        transparency: d.transparency.map(to_domain_transparency),
        reminders: d.reminders.map(to_domain_reminders),
        conference: d.conference.map(to_domain_conference_change),
        out_of_office: d.out_of_office.map(to_domain_out_of_office),
        guest_policy: d.guest_policy.map(to_domain_guest_policy),
    }
}

fn to_domain_patch(p: CalendarEventPatch) -> DomainPatch {
    DomainPatch {
        title: p.title,
        description: p.description,
        location: p.location,
        time: p.time.map(to_domain_event_time),
        attendees: p
            .attendees
            .map(|list| list.into_iter().map(to_domain_attendee_input).collect()),
        recurrence_lines: p.recurrence_lines,
        visibility: p.visibility.map(to_domain_visibility),
        transparency: p.transparency.map(to_domain_transparency),
        reminders: p.reminders.map(to_domain_reminders),
        conference: p.conference.map(to_domain_conference_change),
        out_of_office: p.out_of_office.map(to_domain_out_of_office),
        guest_policy: p.guest_policy.map(to_domain_guest_policy),
    }
}

fn from_domain_source(s: DomainSourceContent) -> CalendarEventSourceContent {
    CalendarEventSourceContent {
        calendar_id: s.calendar_id,
        title: s.title,
        description: s.description,
        location: s.location,
        event_type: from_domain_event_type(s.event_type),
        visibility: from_domain_visibility(s.visibility),
        transparency: from_domain_transparency(s.transparency),
        is_read_only: s.is_read_only,
        reminders: from_domain_reminders(s.reminders),
        creator_email: s.creator_email,
        creator_name: s.creator_name,
    }
}

fn from_domain_attendee(a: DomainAttendee) -> CalendarAttendee {
    CalendarAttendee {
        email: a.email,
        display_name: a.display_name,
        response_status: from_domain_response_status(a.response_status),
        is_organizer: a.is_organizer,
        is_optional: a.is_optional,
        is_self: a.is_self,
        comment: a.comment,
    }
}

fn from_domain_viewer_capabilities(v: DomainViewerCapabilities) -> ViewerCapabilities {
    ViewerCapabilities {
        edit_details: v.edit_details,
        invite_guests: v.invite_guests,
        remove_guests: v.remove_guests,
        set_guest_policy: v.set_guest_policy,
        rsvp: v.rsvp,
        organize: v.organize,
    }
}

fn from_domain_event(e: DomainEvent) -> CalendarEvent {
    CalendarEvent {
        id: e.id,
        owner_id: e.owner_id,
        ical_uid: e.ical_uid,
        calendar_id: e.calendar_id,
        sources: e.sources.into_iter().map(from_domain_source).collect(),
        title: e.title,
        description: e.description,
        location: e.location,
        status: from_domain_event_status(e.status),
        visibility: from_domain_visibility(e.visibility),
        transparency: from_domain_transparency(e.transparency),
        event_type: from_domain_event_type(e.event_type),
        time: from_domain_event_time(e.time),
        recurrence_lines: e.recurrence_lines,
        organizer_email: e.organizer_email,
        organizer_name: e.organizer_name,
        creator_email: e.creator_email,
        creator_name: e.creator_name,
        conference_url: e.conference_url,
        conference_provider: e.conference_provider.map(from_domain_conference_provider),
        sequence: e.sequence,
        is_read_only: e.is_read_only,
        attendees: e.attendees.into_iter().map(from_domain_attendee).collect(),
        reminders: from_domain_reminders(e.reminders),
        guest_policy: from_domain_guest_policy(e.guest_policy),
        is_snapshot: e.is_snapshot,
        viewer_can: from_domain_viewer_capabilities(e.viewer_can),
        created_at: e.created_at,
        updated_at: e.updated_at,
    }
}

fn from_domain_capabilities(c: DomainCapabilities) -> CalendarCapabilities {
    CalendarCapabilities {
        conference_provider: c.conference_provider.map(from_domain_conference_provider),
        remove_conference: c.remove_conference,
        auto_decline: c.auto_decline,
        email_reminders: c.email_reminders,
        custom_recurrence: c.custom_recurrence,
        reset_rsvp: c.reset_rsvp,
        guest_policy: c.guest_policy,
    }
}

fn from_domain_calendar(c: DomainVisibleCalendar) -> VisibleCalendar {
    VisibleCalendar {
        provider: match c.provider {
            DomainCalendarProvider::Google => CalendarProvider::Google,
            DomainCalendarProvider::Outlook => CalendarProvider::Outlook,
        },
        capabilities: from_domain_capabilities(c.capabilities),
        id: c.id,
        email_link_id: c.email_link_id,
        email_address: c.email_address,
        name: c.name,
        color: c.color,
        custom_color: c.custom_color,
        is_primary: c.is_primary,
        is_writable: c.is_writable,
        is_subscription: c.is_subscription,
        contributes_to_availability: c.contributes_to_availability,
        sync_error: c.sync_error,
        default_reminders: c
            .default_reminders
            .into_iter()
            .map(from_domain_reminder_override)
            .collect(),
    }
}

fn from_domain_join_request(r: DomainJoinRequest) -> CalendarJoinRequest {
    CalendarJoinRequest {
        id: r.id,
        event_id: r.event_id,
        requester_id: r.requester_id,
        requester_email: r.requester_email,
        status: match r.status {
            DomainJoinRequestStatus::Pending => CalendarJoinRequestStatus::Pending,
            DomainJoinRequestStatus::Accepted => CalendarJoinRequestStatus::Accepted,
            DomainJoinRequestStatus::Declined => CalendarJoinRequestStatus::Declined,
        },
        created_at: r.created_at,
    }
}
