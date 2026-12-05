//! Calendar drafts and created events, in the wire shape of the
//! CreateCalendarEvent tool's arguments and response, which runs them. Keep
//! the two in step: a review persists these and the tool decodes them.
use calendar_events_core::models::GuestPolicy;
use chrono::{DateTime, NaiveDate, Utc};
use email_validator::EmailAddress;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Create a calendar event.
#[derive(Debug, Serialize, Deserialize, JsonSchema, specta::Type, Clone)]
#[serde(rename_all = "camelCase")]
#[schemars(
    title = "CreateCalendarEvent",
    description = "\
Prepare an event on the user's calendar, inviting any listed attendees through its connected \
provider. In Macro chat this tool opens an inline composer so the user can review, edit, and \
confirm the event; use the tool to present the proposal instead of asking for a redundant \
confirmation in prose. When the pending call is executed, the event is written to the calendar provider \
immediately and attendees receive invitations. Other clients should confirm attendee events \
before executing the call. Do NOT use it for a prompt that came from a channel or document \
thread — the context block names a conversation parent when it did, and there is no surface \
to review a draft in: write the event out in your reply, ask whether to create it, and use \
CreateConfirmedCalendarEvent once the user approves.\n\
\n\
The event lands on the user's primary calendar unless `calendarId` (from ListCalendars) \
targets another one. For recurring events pass RFC 5545 lines in `recurrenceLines`, e.g. \
[\"RRULE:FREQ=WEEKLY;BYDAY=MO\"]. Returns the created event with its `eventId` for later \
updates or deletion. Fails if the user has no writable calendar connected.\n\
\n\
For video conferencing pick at most one of `addMacroCall` (a Macro meeting link, the \
default choice for a Macro user's meeting) or `addConference` (Google Meet or Microsoft Teams, per calendar capabilities). \
A Macro call is created for the user, scheduled to the event's times, and its join link is \
appended to the event's description so every attendee's invitation carries it; it also \
becomes the event's `location` unless a physical `location` was supplied. The returned \
event's `macroCallUrl` holds the link.\n\
\n\
Set `eventType` to \"out_of_office\" to mark the user as out of office (e.g. \"mark me out \
of office Thursday\"). Out-of-office events must land on the user's primary calendar (omit \
`calendarId`), must be timed rather than all-day, and take no attendees or video \
conferencing (leave `addMacroCall` and `addConference` false); use `outOfOffice` to control \
whether conflicting meetings are auto-declined. The type cannot be changed afterward."
)]
pub struct CreateCalendarEvent {
    /// Display title.
    #[schemars(description = "The event title.")]
    pub title: String,

    /// Timed or all-day span.
    #[schemars(
        description = "When the event happens: a timed span with `kind` \"timed\" (startsAt, \
                       endsAt, optional timeZone) or whole days with `kind` \"allDay\" \
                       (startDate, exclusive endDate)."
    )]
    pub time: EventTimeInput,

    /// Optional event body.
    #[schemars(description = "Optional event body/description.")]
    #[serde(default)]
    pub description: Option<String>,

    /// Optional location label.
    #[schemars(description = "Optional physical or virtual location label.")]
    #[serde(default)]
    pub location: Option<String>,

    /// Attendees to invite.
    #[schemars(
        description = "Attendees to invite by email. They are notified by the calendar provider as \
                       soon as the event is created. Omit for a solo event."
    )]
    #[serde(default)]
    pub attendees: Vec<AttendeeInput>,

    /// Recurrence properties.
    #[schemars(
        description = "Raw RFC 5545 recurrence lines (RRULE, RDATE, EXDATE), e.g. \
                       [\"RRULE:FREQ=WEEKLY;BYDAY=MO,WE\"]. Omit for a one-off event."
    )]
    #[serde(default)]
    pub recurrence_lines: Vec<String>,

    /// Calendar to create the event on.
    #[schemars(
        description = "Calendar to create the event on, from ListCalendars. Omit to use the \
                       user's primary calendar."
    )]
    #[serde(default)]
    pub calendar_id: Option<uuid::Uuid>,

    /// Reminder configuration.
    #[schemars(
        description = "Reminder configuration for the event. Omit to use the selected calendar's defaults."
    )]
    #[serde(default)]
    pub reminders: Option<EventRemindersInput>,

    /// Whether to attach a Macro meeting link.
    #[schemars(
        description = "Attach a freshly created Macro call to the event: a Macro meeting link \
                       scheduled to the event's times, written into the event's location and \
                       description. Mutually exclusive with `addConference`."
    )]
    #[serde(default)]
    pub add_macro_call: bool,

    /// Whether to attach the calendar provider's meeting conference.
    #[schemars(
        description = "Attach a conference supported by this calendar: Google Meet or Microsoft Teams. Check ListCalendars capabilities first."
    )]
    #[serde(default, alias = "addGoogleMeet")]
    pub add_conference: bool,

    /// Kind of event to create.
    #[schemars(
        description = "The kind of event: \"default\" for a regular event (the default), or \
                       \"out_of_office\" to mark the user as out of office. Out-of-office \
                       events must be timed, on the primary calendar, and with no attendees."
    )]
    #[serde(default)]
    pub event_type: CalendarEventTypeInput,

    /// Out-of-office decline behavior.
    #[schemars(
        description = "Out-of-office decline behavior, used only when eventType is \
                       \"out_of_office\". Omit to just block the time; set \
                       `autoDeclineMode` to \"decline_all\" or \"decline_new_only\" to have \
                       the calendar integration decline conflicting meetings, optionally with a `declineMessage`."
    )]
    #[serde(default)]
    pub out_of_office: Option<OutOfOfficeInput>,

    /// What guests may do with the event.
    #[schemars(
        description = "What guests may do: `canModify` (change the event; implies \
                       `canInviteOthers`), `canInviteOthers` and `canSeeOtherGuests`. Omit for \
                       the defaults: guests may invite others and see the guest list but not \
                       modify the event. Google calendars only; an Outlook calendar refuses it."
    )]
    #[serde(default)]
    pub guest_policy: Option<GuestPolicy>,
}

/// The mutually exclusive time shape supplied to calendar tools.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum EventTimeInput {
    /// A clock-time event with absolute instants.
    #[serde(rename_all = "camelCase")]
    Timed {
        /// Inclusive start instant, RFC 3339 UTC (e.g. 2026-08-20T17:00:00Z).
        starts_at: DateTime<Utc>,
        /// Exclusive end instant, RFC 3339 UTC. Must be after the start.
        ends_at: DateTime<Utc>,
        /// IANA time zone the event was scheduled in (e.g.
        /// America/New_York). Recurring events expand in this zone.
        #[serde(default)]
        time_zone: Option<String>,
    },
    /// An all-day event spanning whole local dates.
    #[serde(rename_all = "camelCase")]
    AllDay {
        /// Inclusive local start date (YYYY-MM-DD).
        start_date: NaiveDate,
        /// Exclusive local end date (YYYY-MM-DD); the day after the last
        /// covered day, so a one-day event ends the next date.
        end_date: NaiveDate,
    },
}

/// An attendee supplied to a calendar tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AttendeeInput {
    /// Attendee email address.
    #[schemars(description = "The attendee's email address.")]
    pub email: EmailAddress,
    /// Whether attendance is optional.
    #[schemars(
        description = "Whether attendance is optional for this attendee. Defaults to required."
    )]
    #[serde(default)]
    pub is_optional: bool,
}

/// One reminder override supplied to a calendar tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EventReminderOverrideInput {
    /// Provider reminder method. `popup` creates a Macro notification.
    pub method: String,
    /// Minutes before the event start.
    pub minutes: u32,
}

/// Reminder configuration supplied when creating a calendar event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EventRemindersInput {
    /// Whether the selected calendar's default reminders should apply.
    pub use_default: bool,
    /// Overrides used when calendar defaults are disabled.
    #[serde(default)]
    pub overrides: Vec<EventReminderOverrideInput>,
}

/// The kind of event a create tool call makes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum CalendarEventTypeInput {
    /// A regular calendar event.
    #[default]
    Default,
    /// A Google out-of-office status event: primary calendar only, timed, no
    /// attendees, and Google shows the user as away and can auto-decline
    /// conflicting invitations.
    OutOfOffice,
}

/// How an out-of-office event handles conflicting invitations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AutoDeclineModeInput {
    /// Leave conflicting invitations alone.
    DeclineNone,
    /// Decline every conflicting invitation, existing and new.
    DeclineAll,
    /// Decline only invitations that arrive after the event is created.
    DeclineNewOnly,
}

/// Out-of-office decline behavior supplied to the calendar tools.
#[derive(
    Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct OutOfOfficeInput {
    /// How conflicting invitations are handled. Defaults to declining nothing,
    /// so the event only blocks time and shows the away status.
    #[serde(default)]
    pub auto_decline_mode: Option<AutoDeclineModeInput>,
    /// Message returned to organizers whose invitations are auto-declined.
    #[serde(default)]
    pub decline_message: Option<String>,
}

/// An attendee of a calendar event, as returned by calendar tools.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ToolEventAttendee {
    /// Attendee email address.
    pub email: String,
    /// RSVP state: needs_action, accepted, declined, or tentative.
    pub response_status: String,
    /// Whether this attendee organized the event.
    pub is_organizer: bool,
    /// Whether attendance is optional.
    pub is_optional: bool,
}

/// A calendar event as returned by the create and update tools.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ToolCalendarEvent {
    /// Macro calendar event id, used by UpdateCalendarEvent and
    /// DeleteCalendarEvent.
    pub event_id: uuid::Uuid,
    /// Display title.
    pub title: String,
    /// Event start: RFC 3339 UTC instant, or YYYY-MM-DD for all-day events.
    pub start: String,
    /// Exclusive event end: RFC 3339 UTC instant, or YYYY-MM-DD for all-day
    /// events.
    pub end: String,
    /// Whether the event covers whole days.
    pub is_all_day: bool,
    /// IANA time zone the event was scheduled in, when known.
    pub time_zone: Option<String>,
    /// Location label, when set.
    pub location: Option<String>,
    /// Event body, truncated for brevity.
    pub description: Option<String>,
    /// Event status: confirmed, tentative, or cancelled.
    pub status: String,
    /// Whether the event recurs.
    pub is_recurring: bool,
    /// Raw RFC 5545 recurrence properties, when the event recurs.
    pub recurrence_lines: Vec<String>,
    /// Attendees, capped at 20; `attendee_count` has the full number.
    pub attendees: Vec<ToolEventAttendee>,
    /// Total number of attendees.
    #[specta(type = u32)]
    pub attendee_count: usize,
    /// Organizer email address, when known.
    pub organizer_email: Option<String>,
    /// Conference join URL, when a conference is attached.
    pub conference_url: Option<String>,
    /// Join URL of the event's Macro call, when CreateCalendarEvent or
    /// UpdateCalendarEvent was asked for one.
    pub macro_call_url: Option<String>,
    /// Whether the user's calendar prohibits modifying this event.
    pub is_read_only: bool,
    /// Calendar the event belongs to, when known.
    pub calendar_id: Option<uuid::Uuid>,
    /// Display name of that calendar, when known.
    pub calendar_name: Option<String>,
    /// Connected inbox address syncing the calendar, when known. It stays the
    /// user's own address on a colleague's calendar, so it never says whose
    /// calendar it is.
    pub inbox: Option<String>,
    /// Whether the user organizes this event or is a guest on it, through
    /// that inbox; absent when they are neither, can only write that
    /// calendar, or a read-only calendar names them organizer.
    pub my_role: Option<ToolEventRole>,
}

/// What the user is on one copy of an event, through the inbox holding it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ToolEventRole {
    /// The inbox organizes the event, or the event has no guests and is the
    /// user's own. Being able to write someone else's calendar is not this,
    /// nor is a read-only calendar naming them organizer; `viewerCan` says
    /// what the user may do there.
    Organizer,
    /// The inbox is invited to the event.
    Guest,
}
