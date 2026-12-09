//! Calendar mutation domain types mirrored at the RPC boundary.

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

/// A lowercase `#rrggbb` calendar color preference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarColor(String);

/// The color string is not a `#rrggbb` hex color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a calendar color must be a #rrggbb hex color")]
pub struct InvalidCalendarColor;

impl CalendarColor {
    /// Parse `#rrggbb` in either case and normalize to lowercase.
    pub fn parse(value: &str) -> Result<Self, InvalidCalendarColor> {
        let digits = value.strip_prefix('#').ok_or(InvalidCalendarColor)?;
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(InvalidCalendarColor);
        }
        Ok(Self(value.to_ascii_lowercase()))
    }

    /// The color as lowercase `#rrggbb`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// How much of a recurring series an update or guest addition applies to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarUpdateScope {
    /// The entire event or series.
    All,
    /// One occurrence, identified by its original start key.
    ThisEvent {
        /// Stable original-start key of the occurrence.
        recurrence_id: String,
    },
}

/// How much of a recurring series a deletion removes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarDeletionScope {
    /// The entire event or series.
    All,
    /// One occurrence, identified by its original start key.
    ThisEvent {
        /// Stable original-start key of the occurrence.
        recurrence_id: String,
    },
    /// The identified occurrence and everything after it.
    ThisAndFollowing {
        /// Stable original-start key of the first removed occurrence.
        recurrence_id: String,
    },
}

/// How much of a recurring series an RSVP applies to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarRsvpScope {
    /// The entire series, recorded on the master.
    All,
    /// One occurrence, identified by its original start key.
    ThisEvent {
        /// Stable original-start key of the occurrence.
        recurrence_id: String,
    },
}

/// Mutually exclusive time shape of a calendar event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventTime {
    /// An event with absolute instants.
    Timed {
        /// Inclusive start instant.
        starts_at: DateTime<Utc>,
        /// Exclusive end instant.
        ends_at: DateTime<Utc>,
        /// Original IANA time-zone identifier, when supplied.
        time_zone: Option<String>,
    },
    /// An all-day event using RFC 5545's exclusive end date.
    AllDay {
        /// Inclusive local start date.
        start_date: NaiveDate,
        /// Exclusive local end date.
        end_date: NaiveDate,
    },
}

/// Canonical event status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventStatus {
    /// Confirmed event.
    Confirmed,
    /// Tentatively accepted event.
    Tentative,
    /// Cancelled event retained for reconciliation.
    Cancelled,
}

/// Visibility of event details.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventVisibility {
    /// Provider or calendar default.
    Default,
    /// Public event.
    Public,
    /// Private event.
    Private,
    /// Confidential event.
    Confidential,
}

/// Whether an event blocks availability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventTransparency {
    /// Event blocks availability.
    Opaque,
    /// Event does not block availability.
    Transparent,
}

/// Provider event type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventType {
    /// Regular event.
    Default,
    /// Out-of-office status event.
    OutOfOffice,
    /// Focus-time status event.
    FocusTime,
    /// Working-location status event.
    WorkingLocation,
    /// Annual all-day birthday event.
    Birthday,
    /// Event generated from a Gmail message.
    FromGmail,
}

/// How an out-of-office event responds to conflicting invitations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutOfOfficeAutoDeclineMode {
    /// Leave conflicting invitations alone.
    DeclineNone,
    /// Decline every conflicting invitation, existing and new.
    DeclineAllConflictingInvitations,
    /// Decline only invitations arriving after creation.
    DeclineOnlyNewConflictingInvitations,
}

/// Properties for an out-of-office status event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutOfOfficeProperties {
    /// How conflicting invitations are handled.
    pub auto_decline_mode: OutOfOfficeAutoDeclineMode,
    /// Message returned to organizers whose invitations are declined.
    pub decline_message: Option<String>,
}

/// Conferencing system backing an event's join URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConferenceProvider {
    /// Microsoft Teams.
    MicrosoftTeams,
    /// Google Meet.
    GoogleMeet,
    /// Third-party or legacy conference.
    Other,
}

/// Requested change to an event's conferencing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConferenceChange {
    /// Use the provider supported by the selected calendar.
    ProviderDefault,
    /// Generate a Microsoft Teams meeting.
    MicrosoftTeams,
    /// Generate a Google Meet conference.
    GoogleMeet,
    /// Detach any attached conference.
    Removed,
}

/// RSVP state for an attendee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttendeeResponseStatus {
    /// No response made.
    NeedsAction,
    /// Invitation accepted.
    Accepted,
    /// Invitation declined.
    Declined,
    /// Invitation tentatively accepted.
    Tentative,
}

/// Calendar provider discriminator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarProvider {
    /// Google Calendar.
    Google,
    /// Microsoft Outlook Calendar.
    Outlook,
}

/// One event reminder override.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventReminderOverride {
    /// Provider method (e.g. `popup`, `email`).
    pub method: String,
    /// Minutes before event start.
    pub minutes: u32,
}

/// Per-user reminder configuration for an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventReminders {
    /// Whether the calendar's default reminders apply.
    pub use_default: bool,
    /// Explicit reminder overrides when `use_default` is false.
    pub overrides: Vec<EventReminderOverride>,
}

/// Switches an organizer sets on an event bounding guest actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuestPolicy {
    /// Whether guests may modify the event.
    pub can_modify: bool,
    /// Whether guests may invite others.
    pub can_invite_others: bool,
    /// Whether guests may see other guests.
    pub can_see_other_guests: bool,
}

/// What the viewing requester may do with an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewerCapabilities {
    /// Change event details.
    pub edit_details: bool,
    /// Add guests.
    pub invite_guests: bool,
    /// Remove guests.
    pub remove_guests: bool,
    /// Change guest policy.
    pub set_guest_policy: bool,
    /// Answer the invitation.
    pub rsvp: bool,
    /// Act as the organizer.
    pub organize: bool,
}

/// An attendee supplied to a calendar mutation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarAttendeeInput {
    /// Attendee email address.
    pub email: String,
    /// Whether attendance is optional.
    pub is_optional: bool,
    /// Optional RSVP to write for this attendee.
    pub response_status: Option<AttendeeResponseStatus>,
}

/// An attendee on a calendar event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarAttendee {
    /// Normalized email address.
    pub email: String,
    /// Provider display name.
    pub display_name: Option<String>,
    /// RSVP state.
    pub response_status: AttendeeResponseStatus,
    /// Whether this attendee is the organizer.
    pub is_organizer: bool,
    /// Whether attendance is optional.
    pub is_optional: bool,
    /// Whether this attendee is one of the viewing requester's inboxes.
    pub is_self: bool,
    /// Optional attendee comment.
    pub comment: Option<String>,
}

/// User-supplied fields for a new provider event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarEventDraft {
    /// Optional stable creation identity for retryable callers.
    pub idempotency_key: Option<Uuid>,
    /// Display title.
    pub title: String,
    /// Optional event body.
    pub description: Option<String>,
    /// Optional location label.
    pub location: Option<String>,
    /// Timed or all-day shape.
    pub time: EventTime,
    /// Invited attendees.
    pub attendees: Vec<CalendarAttendeeInput>,
    /// Raw RFC 5545 recurrence properties.
    pub recurrence_lines: Vec<String>,
    /// Event visibility.
    pub visibility: Option<EventVisibility>,
    /// Availability behavior.
    pub transparency: Option<EventTransparency>,
    /// Reminder configuration.
    pub reminders: Option<EventReminders>,
    /// Conference to attach on creation.
    pub conference: Option<ConferenceChange>,
    /// Out-of-office properties.
    pub out_of_office: Option<OutOfOfficeProperties>,
    /// Guest permissions.
    pub guest_policy: Option<GuestPolicy>,
}

/// User-supplied patch to an existing provider event. `None` fields stay untouched.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalendarEventPatch {
    /// Replacement title.
    pub title: Option<String>,
    /// Replacement description.
    pub description: Option<String>,
    /// Replacement location.
    pub location: Option<String>,
    /// Replacement time.
    pub time: Option<EventTime>,
    /// Replacement attendee list.
    pub attendees: Option<Vec<CalendarAttendeeInput>>,
    /// Replacement recurrence lines.
    pub recurrence_lines: Option<Vec<String>>,
    /// Replacement visibility.
    pub visibility: Option<EventVisibility>,
    /// Replacement transparency.
    pub transparency: Option<EventTransparency>,
    /// Replacement reminders.
    pub reminders: Option<EventReminders>,
    /// Conference change.
    pub conference: Option<ConferenceChange>,
    /// Replacement out-of-office properties.
    pub out_of_office: Option<OutOfOfficeProperties>,
    /// Replacement guest policy.
    pub guest_policy: Option<GuestPolicy>,
}

/// Content carried by one provider copy of an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarEventSourceContent {
    /// Calendar this copy lives on.
    pub calendar_id: Uuid,
    /// Display title.
    pub title: String,
    /// Optional event body.
    pub description: Option<String>,
    /// Optional location label.
    pub location: Option<String>,
    /// Provider event type.
    pub event_type: EventType,
    /// Event visibility.
    pub visibility: EventVisibility,
    /// Availability behavior.
    pub transparency: EventTransparency,
    /// Whether the copy's calendar prohibits editing.
    pub is_read_only: bool,
    /// Reminder configuration of this copy.
    pub reminders: EventReminders,
    /// Provider-reported creator email.
    pub creator_email: Option<String>,
    /// Provider-reported creator display name.
    pub creator_name: Option<String>,
}

/// A stable Macro calendar event entity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarEvent {
    /// Macro entity identifier.
    pub id: Uuid,
    /// Macro user who owns this event entity.
    pub owner_id: String,
    /// RFC 5545 UID.
    pub ical_uid: String,
    /// Canonical calendar identifier, when known.
    pub calendar_id: Option<Uuid>,
    /// Content of every active copy, canonical first.
    pub sources: Vec<CalendarEventSourceContent>,
    /// Display title.
    pub title: String,
    /// Optional event body.
    pub description: Option<String>,
    /// Optional location label.
    pub location: Option<String>,
    /// Event status.
    pub status: EventStatus,
    /// Event visibility.
    pub visibility: EventVisibility,
    /// Availability behavior.
    pub transparency: EventTransparency,
    /// Provider event type.
    pub event_type: EventType,
    /// Timed or all-day shape.
    pub time: EventTime,
    /// Raw RFC 5545 recurrence properties.
    pub recurrence_lines: Vec<String>,
    /// Organizer email.
    pub organizer_email: Option<String>,
    /// Organizer display name.
    pub organizer_name: Option<String>,
    /// Creator email.
    pub creator_email: Option<String>,
    /// Creator display name.
    pub creator_name: Option<String>,
    /// Direct conference join URL.
    pub conference_url: Option<String>,
    /// Conferencing system backing `conference_url`.
    pub conference_provider: Option<ConferenceProvider>,
    /// Provider/iCalendar sequence number.
    pub sequence: u32,
    /// Whether the canonical source's calendar prohibits editing.
    pub is_read_only: bool,
    /// Attendees.
    pub attendees: Vec<CalendarAttendee>,
    /// Per-user reminder configuration.
    pub reminders: EventReminders,
    /// Guest permissions.
    pub guest_policy: GuestPolicy,
    /// Whether this is a private snapshot of a shared event.
    pub is_snapshot: bool,
    /// Viewer capabilities resolved for this event.
    pub viewer_can: ViewerCapabilities,
    /// Entity creation time.
    pub created_at: DateTime<Utc>,
    /// Entity update time.
    pub updated_at: DateTime<Utc>,
}

/// Provider capabilities available on a calendar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarCapabilities {
    /// Meeting system available for new conferences.
    pub conference_provider: Option<ConferenceProvider>,
    /// Whether an existing conference can be detached.
    pub remove_conference: bool,
    /// Whether event-level auto-decline is supported.
    pub auto_decline: bool,
    /// Whether email reminders are supported.
    pub email_reminders: bool,
    /// Whether custom RFC 5545 recurrence lines can be written.
    pub custom_recurrence: bool,
    /// Whether an attendee can reset their RSVP to unanswered.
    pub reset_rsvp: bool,
    /// Whether the organizer can set guest permissions.
    pub guest_policy: bool,
}

/// A calendar visible to the acting user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibleCalendar {
    /// Calendar provider.
    pub provider: CalendarProvider,
    /// Provider features available on this calendar.
    pub capabilities: CalendarCapabilities,
    /// Persisted Macro calendar identifier.
    pub id: Uuid,
    /// Connected inbox syncing this calendar.
    pub email_link_id: Uuid,
    /// Connected inbox email address.
    pub email_address: String,
    /// Provider display name.
    pub name: String,
    /// Provider color.
    pub color: Option<String>,
    /// User's custom color override (`#rrggbb`).
    pub custom_color: Option<String>,
    /// Whether this is its account's primary calendar.
    pub is_primary: bool,
    /// Whether the grant can create and modify events here.
    pub is_writable: bool,
    /// Whether the calendar is a subscribed feed.
    pub is_subscription: bool,
    /// Whether this calendar counts toward busy time.
    pub contributes_to_availability: bool,
    /// Persistent sync error surfaced on this calendar.
    pub sync_error: Option<String>,
    /// Default reminders for events using calendar defaults.
    pub default_reminders: Vec<EventReminderOverride>,
}

/// Status of a request to join a channel-shared event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarJoinRequestStatus {
    /// Waiting on the sharer.
    Pending,
    /// Sharer accepted and invited the requester.
    Accepted,
    /// Sharer declined.
    Declined,
}

/// A channel member's request to be added as a guest of a shared event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarJoinRequest {
    /// Request identifier.
    pub id: Uuid,
    /// Sharer's event identifier.
    pub event_id: Uuid,
    /// Macro user asking to join.
    pub requester_id: String,
    /// Email address invited upon acceptance.
    pub requester_email: String,
    /// Current status.
    pub status: CalendarJoinRequestStatus,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
}

/// Inputs for [`crate::CalendarMutations::create_event`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateEventParams {
    /// Optional connected inbox whose primary calendar receives the event.
    pub email_link_id: Option<Uuid>,
    /// Optional exact calendar id.
    pub calendar_id: Option<Uuid>,
    /// Event fields to create.
    pub draft: CalendarEventDraft,
    /// Mint a Macro call and attach its join link before creating the event.
    pub macro_call: bool,
}

/// Inputs for [`crate::CalendarMutations::update_event`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateEventParams {
    /// Event identifier.
    pub event_id: Uuid,
    /// Optional calendar copy selector.
    pub calendar_id: Option<Uuid>,
    /// Fields to patch.
    pub patch: CalendarEventPatch,
    /// Scope of the update across a recurring series.
    pub scope: CalendarUpdateScope,
    /// Switch the event to a Macro call in this write.
    pub macro_call: bool,
}

/// Inputs for [`crate::CalendarMutations::delete_event`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteEventParams {
    /// Event identifier.
    pub event_id: Uuid,
    /// Optional calendar copy selector.
    pub calendar_id: Option<Uuid>,
    /// Scope of the deletion.
    pub scope: CalendarDeletionScope,
}

/// Inputs for [`crate::CalendarMutations::respond_to_event`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RespondToEventParams {
    /// Event identifier.
    pub event_id: Uuid,
    /// Optional calendar copy selector.
    pub calendar_id: Option<Uuid>,
    /// Attendance response to record.
    pub response: AttendeeResponseStatus,
    /// Scope of the response.
    pub scope: CalendarRsvpScope,
    /// Optional connected address responding.
    pub responding_email: Option<String>,
}

/// Inputs for [`crate::CalendarMutations::invite_guests`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InviteGuestsParams {
    /// Event identifier.
    pub event_id: Uuid,
    /// Optional calendar copy selector.
    pub calendar_id: Option<Uuid>,
    /// Guests to add.
    pub guests: Vec<CalendarAttendeeInput>,
    /// Scope of the guest addition.
    pub scope: CalendarUpdateScope,
}
