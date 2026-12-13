//! Calendar domain models.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::time_zone::ReminderTimeZones;

pub use super::acting::{ActorInboxes, InboxOwnership, OwnOrganizers, OwnedInbox};
pub use super::capabilities::{GuestPolicy, ViewerCapabilities};

/// Read and write events on every calendar the user can access. Covers the
/// event list, get, instances, insert, patch, and watch calls.
pub const GOOGLE_CALENDAR_EVENTS_SCOPE: &str = "https://www.googleapis.com/auth/calendar.events";

/// Read the user's calendar subscriptions. Covers the `calendarList` call that
/// discovers which calendars to sync.
pub const GOOGLE_CALENDAR_LIST_SCOPE: &str =
    "https://www.googleapis.com/auth/calendar.calendarlist.readonly";

/// The Google Calendar scopes Macro requests for the calendar capability.
pub const GOOGLE_CALENDAR_SCOPES: [&str; 2] =
    [GOOGLE_CALENDAR_EVENTS_SCOPE, GOOGLE_CALENDAR_LIST_SCOPE];

/// The single broad scope Macro requested before narrowing to the two above.
/// Google keeps a granted scope for the life of the grant, so inboxes connected
/// before the narrowing still report it; it is what [`GoogleScopeSet::without_calendar`]
/// must strip beyond the two scopes Macro requests today. It deliberately does
/// not count towards the capability: an inbox reports it without Macro having
/// asked for calendar in this era, so the user re-grants through the normal
/// prompt (or drops it entirely by removing Macro's access at Google).
pub const GOOGLE_CALENDAR_FULL_SCOPE: &str = "https://www.googleapis.com/auth/calendar";

/// Build the space-delimited calendar scope fragment for an OAuth authorization URL.
pub fn google_calendar_scope_parameter() -> String {
    GOOGLE_CALENDAR_SCOPES.join(" ")
}

/// A normalized, deterministic set of OAuth scopes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoogleScopeSet(BTreeSet<String>);

impl GoogleScopeSet {
    /// Parse the space-delimited `scope` field returned by Google.
    pub fn parse(value: &str) -> Self {
        Self(
            value
                .split_ascii_whitespace()
                .map(ToOwned::to_owned)
                .collect(),
        )
    }

    /// Construct a scope set from stored values.
    pub fn from_scopes(scopes: impl IntoIterator<Item = String>) -> Self {
        Self(scopes.into_iter().collect())
    }

    /// Return the sorted scope values for durable storage.
    pub fn into_vec(self) -> Vec<String> {
        self.0.into_iter().collect()
    }

    /// Return whether a particular scope is present.
    pub fn contains(&self, scope: &str) -> bool {
        self.0.contains(scope)
    }

    /// Return whether the complete Macro calendar capability is present.
    pub fn has_calendar_capability(&self) -> bool {
        GOOGLE_CALENDAR_SCOPES
            .iter()
            .all(|scope| self.contains(scope))
    }

    /// Return the same grant without any Google Calendar scope, leaving the
    /// Gmail capability untouched. Every calendar scope is dropped, not just
    /// the two Macro requests, so a grant that carries a broader calendar
    /// scope cannot keep the capability alive.
    pub fn without_calendar(self) -> Self {
        Self(
            self.0
                .into_iter()
                .filter(|scope| !scope.starts_with(GOOGLE_CALENDAR_SCOPE_PREFIX))
                .collect(),
        )
    }
}

/// Every Google Calendar scope shares this prefix.
const GOOGLE_CALENDAR_SCOPE_PREFIX: &str = "https://www.googleapis.com/auth/calendar";

/// Why a Google grant is being recorded, which decides how it interacts with a
/// standing calendar opt-out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarGrantIntent {
    /// The consent flow explicitly asked for calendar access, so the user is
    /// (re-)enabling the capability: clear any standing opt-out.
    CalendarRequested,
    /// Calendar scopes, if any are present, only rode along from an earlier
    /// grant (`include_granted_scopes=true`) or a token-discovery probe. A
    /// standing opt-out keeps calendar off and the scopes are not recorded.
    Incidental,
}

/// A watch channel that must be closed at Google after its calendar is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarWatchRelease {
    /// Channel identifier Macro opened the watch with.
    pub channel_id: String,
    /// Provider-assigned resource identifier for the watched calendar.
    pub resource_id: String,
}

/// What a completed calendar disconnect leaves for the caller to finish at the
/// provider. Local state is already gone by the time this is returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisconnectedCalendar {
    /// Token identity of the disconnected inbox, for closing its channels.
    pub token_identity: CalendarLinkTokenIdentity,
    /// Push channels that were open when the calendar was removed.
    pub watch_channels: Vec<CalendarWatchRelease>,
}

/// The mutually exclusive time shape of a calendar event.
///
/// Fields are renamed per variant rather than with `rename_all_fields`
/// because utoipa only honors variant-level serde renames when it
/// derives the OpenAPI schema.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum EventTime {
    /// An event with absolute instants.
    #[serde(rename_all = "camelCase")]
    Timed {
        /// Inclusive start instant.
        starts_at: DateTime<Utc>,
        /// Exclusive end instant; equal to the start for an imported point event.
        ends_at: DateTime<Utc>,
        /// Original IANA time-zone identifier, when supplied.
        time_zone: Option<String>,
    },
    /// An all-day event using RFC 5545's exclusive end date.
    #[serde(rename_all = "camelCase")]
    AllDay {
        /// Inclusive local start date.
        start_date: NaiveDate,
        /// Exclusive local end date.
        end_date: NaiveDate,
    },
}

impl EventTime {
    /// Validate a stored event, including a timed point with no occupied duration.
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Timed {
                starts_at, ends_at, ..
            } => ends_at >= starts_at,
            Self::AllDay {
                start_date,
                end_date,
            } => end_date > start_date,
        }
    }

    /// Whether the event occupies a positive duration. User time writes require this.
    pub fn has_positive_duration(&self) -> bool {
        match self {
            Self::Timed {
                starts_at, ends_at, ..
            } => ends_at > starts_at,
            Self::AllDay {
                start_date,
                end_date,
            } => end_date > start_date,
        }
    }

    /// Return the stable occurrence key derived from this span's start.
    pub fn occurrence_key(&self) -> String {
        match self {
            Self::Timed { starts_at, .. } => starts_at.to_rfc3339(),
            Self::AllDay { start_date, .. } => start_date.to_string(),
        }
    }

    /// Query membership: spans overlap the range and points use [start, end).
    pub fn overlaps(&self, range: &OccurrenceRange) -> bool {
        match self {
            Self::Timed {
                starts_at, ends_at, ..
            } => {
                starts_at < &range.ends_at
                    && (ends_at > &range.starts_at
                        || (ends_at == starts_at && starts_at >= &range.starts_at))
            }
            Self::AllDay {
                start_date,
                end_date,
            } => start_date < &range.end_date && end_date > &range.start_date,
        }
    }
}

/// Canonical event status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum EventStatus {
    /// Confirmed event.
    #[default]
    Confirmed,
    /// Tentatively accepted event.
    Tentative,
    /// Cancelled event retained for reconciliation.
    Cancelled,
}

impl EventStatus {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Confirmed => "confirmed",
            Self::Tentative => "tentative",
            Self::Cancelled => "cancelled",
        }
    }
}

/// Visibility of event details.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum EventVisibility {
    /// Provider or calendar default.
    #[default]
    Default,
    /// Public event.
    Public,
    /// Private event.
    Private,
    /// Confidential event.
    Confidential,
}

impl EventVisibility {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Public => "public",
            Self::Private => "private",
            Self::Confidential => "confidential",
        }
    }
}

/// Whether an event blocks availability.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum EventTransparency {
    /// Event blocks availability.
    #[default]
    Opaque,
    /// Event does not block availability.
    Transparent,
}

impl EventTransparency {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Opaque => "opaque",
            Self::Transparent => "transparent",
        }
    }
}

/// Google's event type: ordinary meetings versus the status-style entries
/// (working location, out of office, focus time, birthdays) Google renders
/// and notifies differently. Immutable at the provider after creation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum EventType {
    /// Regular event; also the fallback for provider types Macro does not
    /// know, so a new Google type never breaks ingestion.
    #[default]
    Default,
    /// Out-of-office status event.
    OutOfOffice,
    /// Focus-time status event.
    FocusTime,
    /// Working-location status event.
    WorkingLocation,
    /// Annual all-day birthday event.
    Birthday,
    /// Event Google generated from a Gmail message.
    FromGmail,
}

impl EventType {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::OutOfOffice => "out_of_office",
            Self::FocusTime => "focus_time",
            Self::WorkingLocation => "working_location",
            Self::Birthday => "birthday",
            Self::FromGmail => "from_gmail",
        }
    }

    /// Whether this is the regular event type. Kept out of serialized
    /// projections so projections stored before event types were modeled
    /// still compare equal to fresh ones.
    pub fn is_default(&self) -> bool {
        *self == Self::Default
    }

    /// Whether `useDefault` reminders resolve to the calendar's defaults.
    /// Google never notifies for status-style events — its clients offer no
    /// notification setting on them — so their `useDefault` resolves to no
    /// reminders. Explicit overrides still apply on every type.
    pub fn uses_calendar_default_reminders(self) -> bool {
        matches!(self, Self::Default | Self::FromGmail)
    }
}

/// How an out-of-office event responds to conflicting invitations, mirroring
/// Google's `autoDeclineMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum OutOfOfficeAutoDeclineMode {
    /// Leave conflicting invitations alone. The default, so an out-of-office
    /// event only blocks time and shows the status until the user asks for
    /// declines.
    #[default]
    DeclineNone,
    /// Decline every conflicting invitation, existing and new.
    DeclineAllConflictingInvitations,
    /// Decline only invitations that arrive after the event is created.
    DeclineOnlyNewConflictingInvitations,
}

impl OutOfOfficeAutoDeclineMode {
    /// The provider representation Google's `autoDeclineMode` field expects.
    pub fn as_google_str(self) -> &'static str {
        match self {
            Self::DeclineNone => "declineNone",
            Self::DeclineAllConflictingInvitations => "declineAllConflictingInvitations",
            Self::DeclineOnlyNewConflictingInvitations => "declineOnlyNewConflictingInvitations",
        }
    }
}

/// The extra properties Google requires on an out-of-office event, mirroring
/// its `outOfOfficeProperties` block. Their presence on a draft or patch is
/// what marks the mutation as out-of-office.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct OutOfOfficeProperties {
    /// How conflicting invitations are handled while the user is out.
    #[serde(default)]
    pub auto_decline_mode: OutOfOfficeAutoDeclineMode,
    /// Message returned to organizers whose invitations are auto-declined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decline_message: Option<String>,
}

/// Explicit, versioned authorization to decline invitations while away.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomaticDeclinePolicy {
    /// Changes only when the user changes the decline policy.
    pub id: Uuid,
    /// Invitations created before this instant are excluded in new-only mode.
    pub enabled_at: DateTime<Utc>,
    /// Decline mode and the user's optional reply.
    pub properties: OutOfOfficeProperties,
}

/// The conferencing system backing an event's join URL.
///
/// Calendars can create Google Meet or Microsoft Teams according to their
/// capabilities. Imported third-party conferences are labeled separately.
/// Omitting a conference change preserves the current conference; explicit
/// changes still require provider and calendar capability validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
pub enum ConferenceProvider {
    /// Microsoft Teams.
    MicrosoftTeams,
    /// Google Meet.
    GoogleMeet,
    /// A third-party or legacy conference Macro leaves untouched.
    Other,
}

impl ConferenceProvider {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GoogleMeet => "google_meet",
            Self::MicrosoftTeams => "microsoft_teams",
            Self::Other => "other",
        }
    }
}

/// A requested change to an event's conferencing. Omitting the field leaves
/// the existing conference untouched; only these values change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ConferenceChange {
    /// Use the meeting provider supported by the selected calendar.
    ProviderDefault,
    /// Generate a Microsoft Teams meeting using the connected calendar.
    MicrosoftTeams,
    /// Generate a new Google Meet conference and attach it.
    GoogleMeet,
    /// Detach whatever conference is currently attached.
    #[serde(rename = "none")]
    Removed,
}

/// An attendee on a calendar event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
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

/// RSVP state for an attendee.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum AttendeeResponseStatus {
    /// No response has been made.
    #[default]
    NeedsAction,
    /// Invitation accepted.
    Accepted,
    /// Invitation declined.
    Declined,
    /// Invitation tentatively accepted.
    Tentative,
}

impl AttendeeResponseStatus {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NeedsAction => "needs_action",
            Self::Accepted => "accepted",
            Self::Declined => "declined",
            Self::Tentative => "tentative",
        }
    }
}

/// Reminder method that fires a Macro notification. Google's other method,
/// `email`, is delivered by Google itself and is only stored for round-trip
/// fidelity.
pub const REMINDER_METHOD_POPUP: &str = "popup";

/// Reminder method Google delivers itself as an email.
pub const REMINDER_METHOD_EMAIL: &str = "email";

/// Google caps reminder offsets at four weeks before the event.
pub const REMINDER_MINUTES_MAX: u32 = 40_320;

/// Google caps an event at five reminder overrides.
pub const REMINDER_OVERRIDES_MAX: usize = 5;

/// One reminder: how it alerts and how many minutes before the event start
/// (before midnight in the calendar's zone for all-day events) it fires.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct EventReminderOverride {
    /// Provider method, stored verbatim; only `popup` fires Macro
    /// notifications.
    pub method: String,
    /// Minutes before the event start.
    pub minutes: u32,
}

/// Per-user reminder configuration for an event, mirroring Google's model:
/// either the calendar's default reminders apply, or the explicit overrides
/// replace them entirely.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct EventReminders {
    /// Whether the calendar's default reminders apply.
    pub use_default: bool,
    /// Explicit reminders replacing the defaults when `use_default` is off.
    #[serde(default)]
    pub overrides: Vec<EventReminderOverride>,
}

impl Default for EventReminders {
    fn default() -> Self {
        Self {
            use_default: true,
            overrides: Vec::new(),
        }
    }
}

impl EventReminders {
    /// Whether this is the provider default configuration. Kept out of
    /// serialized projections so projections stored before reminders were
    /// modeled still compare equal to fresh ones.
    pub fn is_default(&self) -> bool {
        self.use_default && self.overrides.is_empty()
    }

    /// Resolve the deduplicated, sorted popup offsets that fire Macro
    /// notifications, applying the calendar defaults when configured.
    pub fn popup_minutes(&self, calendar_defaults: &[EventReminderOverride]) -> Vec<u32> {
        let overrides = if self.use_default {
            calendar_defaults
        } else {
            &self.overrides
        };
        let mut minutes: Vec<u32> = overrides
            .iter()
            .filter(|reminder| reminder.method == REMINDER_METHOD_POPUP)
            .map(|reminder| reminder.minutes)
            .collect();
        minutes.sort_unstable();
        minutes.dedup();
        minutes
    }
}

/// The content one provider copy of an event carries.
///
/// Google keeps these fields per calendar copy: a shared calendar's copy of a
/// member's event can have its own title, type, reminders, and access role.
/// The entity holds its canonical source's values. Every other copy's values
/// are read from here so a client can show the copy that belongs to the
/// calendar being viewed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct CalendarEventSourceContent {
    /// Calendar this copy lives on.
    pub calendar_id: Uuid,
    /// Display title.
    pub title: String,
    /// Optional event body.
    pub description: Option<String>,
    /// Optional physical or virtual location label.
    pub location: Option<String>,
    /// Provider event type.
    pub event_type: EventType,
    /// Event visibility.
    pub visibility: EventVisibility,
    /// Availability behavior.
    pub transparency: EventTransparency,
    /// Whether the calendar's access role prohibits editing this copy.
    pub is_read_only: bool,
    /// Reminder configuration of this copy.
    pub reminders: EventReminders,
    /// Provider-reported creator email.
    pub creator_email: Option<String>,
    /// Provider-reported creator display name.
    pub creator_name: Option<String>,
    /// Provider event color identifier on this copy (`"1"`–`"11"` on Google).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_id: Option<String>,
}

/// A stable, first-class Macro calendar event entity.
///
/// Content fields hold the canonical source's values: the account's primary
/// calendar copy when one is synced, else the freshest remaining copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    /// Macro entity identifier.
    pub id: Uuid,
    /// Macro user who owns this event entity.
    pub owner_id: String,
    /// RFC 5545 UID used to reconcile provider and email sources.
    pub ical_uid: String,
    /// Calendar the canonical source belongs to, when known. Absent only in
    /// projections stored before calendars were attributed.
    #[serde(default)]
    pub calendar_id: Option<Uuid>,
    /// Content of every active copy of this event, canonical first: the
    /// primary calendar's copy, then the freshest. A client picks the copy
    /// whose calendar it is showing and falls back to the first. Populated
    /// only on the read path, so stored projections omit it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<CalendarEventSourceContent>,
    /// Display title.
    pub title: String,
    /// Optional event body.
    pub description: Option<String>,
    /// Optional physical or virtual location label.
    pub location: Option<String>,
    /// Event status.
    pub status: EventStatus,
    /// Event visibility.
    pub visibility: EventVisibility,
    /// Availability behavior.
    pub transparency: EventTransparency,
    /// Provider event type. Skipped when it is the regular type so
    /// projections stored before event types were modeled still compare
    /// equal.
    #[serde(default, skip_serializing_if = "EventType::is_default")]
    pub event_type: EventType,
    /// Timed or all-day shape.
    pub time: EventTime,
    /// Raw RFC 5545 recurrence properties (`RRULE`, `RDATE`, `EXDATE`).
    pub recurrence_lines: Vec<String>,
    /// Organizer email.
    pub organizer_email: Option<String>,
    /// Organizer display name.
    pub organizer_name: Option<String>,
    /// Provider-reported creator email. Distinct from the organizer when
    /// someone writes onto a calendar they do not own. Omitted from stored
    /// projections when unknown so events ingested before this field still
    /// compare equal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator_email: Option<String>,
    /// Provider-reported creator display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator_name: Option<String>,
    /// Provider event color identifier of the canonical copy (`"1"`–`"11"` on
    /// Google). Omitted from stored projections when absent so events synced
    /// without an event color still compare equal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_id: Option<String>,
    /// Direct join URL when known.
    pub conference_url: Option<String>,
    /// Which conferencing system backs `conference_url`. `None` whenever no
    /// conference is attached.
    #[serde(default)]
    pub conference_provider: Option<ConferenceProvider>,
    /// Provider/iCalendar sequence number.
    pub sequence: u32,
    /// Whether the canonical source's calendar prohibits editing it.
    pub is_read_only: bool,
    /// Attendees, keyed by email during persistence.
    pub attendees: Vec<CalendarAttendee>,
    /// Per-user reminder configuration. Skipped when it is the provider
    /// default so projections stored before reminders were modeled still
    /// compare equal.
    #[serde(default, skip_serializing_if = "EventReminders::is_default")]
    pub reminders: EventReminders,
    /// What the organizer lets guests do: the canonical copy's values, or
    /// Google's defaults for an event synced before the policy was modeled.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schema(required = true))]
    pub guest_policy: GuestPolicy,
    /// Whether this is a snapshot of a meeting shared with the owner, which
    /// Macro added to their calendar as a private copy: the meeting's changes
    /// never reach it, and nothing done to it reaches the meeting.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schema(required = true))]
    pub is_snapshot: bool,
    /// What the viewing requester may do with the event. Resolved only on
    /// the read path, alongside each attendee's `is_self`; nothing when no
    /// viewer is known. Source projections never store it.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schema(required = true))]
    pub viewer_can: ViewerCapabilities,
    /// Entity creation time.
    pub created_at: DateTime<Utc>,
    /// Entity update time.
    pub updated_at: DateTime<Utc>,
}

/// An exception to one instance of a recurring event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEventOverride {
    /// Per-occurrence reminder settings. None inherits the series settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminders: Option<EventReminders>,
    /// Explicit per-occurrence away policy, including an explicit disabled mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic_decline: Option<AutomaticDeclinePolicy>,
    /// Occurrence scheduling revision, independent of the master.
    pub sequence: Option<u32>,
    /// Provider last-modified time for this exception.
    pub source_updated_at: Option<DateTime<Utc>>,
    /// Stable recurrence identifier from the source.
    pub recurrence_id: String,
    /// Original occurrence start.
    pub original_time: EventStart,
    /// Replacement time.
    pub time: EventTime,
    /// Optional replacement title.
    pub title: Option<String>,
    /// Optional replacement description.
    pub description: Option<String>,
    /// Optional replacement location.
    pub location: Option<String>,
    /// Replacement provider event color identifier for this occurrence alone
    /// (`""` clears a series color back to the calendar's color). Omitted when
    /// the occurrence inherits the series color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_id: Option<String>,
    /// Optional replacement status.
    pub status: Option<EventStatus>,
    /// Instance visibility, when explicitly supplied by the provider. Kept
    /// on the source snapshot so team views do not lose privacy information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<EventVisibility>,
    /// Instance availability, when explicitly supplied by the provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transparency: Option<EventTransparency>,
    /// Replacement attendee list for this occurrence alone. `None` inherits
    /// the series attendees. Google carries the complete list on every
    /// exception it returns, so a single instance-scoped RSVP — including the
    /// auto-decline an out-of-office event performs — arrives here rather than
    /// on the master.
    pub attendees: Option<Vec<CalendarAttendee>>,
}

impl CalendarEventOverride {
    /// The content this exception replaces on its occurrence.
    pub fn content(&self) -> OccurrenceContent<'_> {
        OccurrenceContent {
            title: self.title.as_deref(),
            description: self.description.as_deref(),
            location: self.location.as_deref(),
            color_id: self.color_id.as_deref(),
            status: self.status,
        }
    }

    /// Overlay this exception on its series event so the event reads as the
    /// overridden occurrence: the exception's content, its time, and its own
    /// attendee list when it carries one.
    pub fn apply_to(&self, event: &mut CalendarEvent) {
        event.apply_occurrence_content(self.content());
        event.time = self.time.clone();
        if let Some(reminders) = &self.reminders {
            event.reminders = reminders.clone();
            for source in &mut event.sources {
                source.reminders = reminders.clone();
            }
        }
        if let Some(visibility) = self.visibility {
            event.visibility = visibility;
        }
        if let Some(transparency) = self.transparency {
            event.transparency = transparency;
        }
        if let Some(attendees) = &self.attendees {
            event.attendees = attendees.clone();
        }
    }
}

/// The content an exception replaces on one occurrence of a series. A field
/// left `None` inherits the series value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OccurrenceContent<'a> {
    /// Replacement title.
    pub title: Option<&'a str>,
    /// Replacement description.
    pub description: Option<&'a str>,
    /// Replacement location.
    pub location: Option<&'a str>,
    /// Replacement provider event color identifier (`""` clears a series color).
    pub color_id: Option<&'a str>,
    /// Replacement status.
    pub status: Option<EventStatus>,
}

impl CalendarEvent {
    /// Read this series event as one occurrence: the exception's content
    /// replaces the series content on the entity and on every calendar copy,
    /// so a client showing any copy sees the occurrence's own text.
    pub fn apply_occurrence_content(&mut self, content: OccurrenceContent<'_>) {
        if let Some(title) = content.title {
            self.title = title.to_string();
            for source in &mut self.sources {
                source.title = title.to_string();
            }
        }
        if let Some(description) = content.description {
            self.description = Some(description.to_string());
            for source in &mut self.sources {
                source.description = Some(description.to_string());
            }
        }
        if let Some(location) = content.location {
            self.location = Some(location.to_string());
            for source in &mut self.sources {
                source.location = Some(location.to_string());
            }
        }
        if let Some(color_id) = content.color_id {
            let next = (!color_id.is_empty()).then(|| color_id.to_string());
            self.color_id.clone_from(&next);
            for source in &mut self.sources {
                source.color_id.clone_from(&next);
            }
        }
        if let Some(status) = content.status {
            self.status = status;
        }
    }
}

/// A start-only value used to identify an overridden occurrence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EventStart {
    /// Absolute start instant.
    Timed(DateTime<Utc>),
    /// Local all-day start.
    AllDay(NaiveDate),
}

impl EventStart {
    /// Return the stable recurrence key derived from this start.
    pub fn occurrence_key(&self) -> String {
        match self {
            Self::Timed(starts_at) => starts_at.to_rfc3339(),
            Self::AllDay(start_date) => start_date.to_string(),
        }
    }
}

/// A materialized recurrence instance optimized for range queries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct CalendarOccurrence {
    /// Owning event entity.
    pub event_id: Uuid,
    /// Stable key within the event.
    pub occurrence_key: String,
    /// Provider recurrence identifier, when applicable.
    pub recurrence_id: Option<String>,
    /// Instance time.
    pub time: EventTime,
    /// Whether the instance was cancelled.
    pub is_cancelled: bool,
}

/// Opaque keyset position for a deterministic occurrence page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarOccurrenceCursor {
    /// Normalized UTC occurrence start used by the database ordering.
    pub starts_at: DateTime<Utc>,
    /// Event tie-breaker.
    pub event_id: Uuid,
    /// Stable occurrence tie-breaker within the event.
    pub occurrence_key: String,
}

impl CalendarOccurrenceCursor {
    /// Build the database ordering position for an occurrence.
    pub fn from_occurrence(occurrence: &CalendarOccurrence) -> Self {
        let starts_at = match occurrence.time {
            EventTime::Timed { starts_at, .. } => starts_at,
            EventTime::AllDay { start_date, .. } => start_date
                .and_hms_opt(0, 0, 0)
                .expect("midnight is a valid time")
                .and_utc(),
        };
        Self {
            starts_at,
            event_id: occurrence.event_id,
            occurrence_key: occurrence.occurrence_key.clone(),
        }
    }
}

/// What an exception replaces on one listed occurrence of a series. A field
/// left `None` inherits the series value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OccurrenceException {
    /// Replacement title.
    pub title: Option<String>,
    /// Replacement description.
    pub description: Option<String>,
    /// Replacement location.
    pub location: Option<String>,
    /// Replacement provider event color identifier (`""` clears a series color).
    pub color_id: Option<String>,
    /// Replacement status.
    pub status: Option<EventStatus>,
    /// Instance-scoped attendee list replacing the series list for this
    /// occurrence alone.
    pub attendees: Option<Vec<CalendarAttendee>>,
}

impl OccurrenceException {
    /// The content this exception replaces on its occurrence.
    pub fn content(&self) -> OccurrenceContent<'_> {
        OccurrenceContent {
            title: self.title.as_deref(),
            description: self.description.as_deref(),
            location: self.location.as_deref(),
            color_id: self.color_id.as_deref(),
            status: self.status,
        }
    }
}

/// One occurrence of a viewport query: the series event as stored, the
/// instance, the instance's exception, and the connected inbox the event
/// syncs through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OccurrenceListing {
    /// The series event, without the occurrence's exception applied.
    pub event: CalendarEvent,
    /// The materialized instance.
    pub occurrence: CalendarOccurrence,
    /// Connected inbox whose grant backs the event (`source_link_id`).
    pub link_id: Uuid,
    /// The instance's exception content, empty when it has none.
    pub exception: OccurrenceException,
}

impl OccurrenceListing {
    /// Read the series event as this occurrence: the exception's content and
    /// attendee list replace the series values.
    pub fn into_occurrence_event(self) -> (CalendarEvent, CalendarOccurrence) {
        let Self {
            mut event,
            occurrence,
            exception,
            ..
        } = self;
        let has_override = exception.status.is_some() || exception.attendees.is_some();
        event.apply_occurrence_content(exception.content());
        if let Some(attendees) = exception.attendees {
            event.attendees = attendees;
        }
        if has_override {
            event.viewer_can = event
                .viewer_can
                .for_occurrence_attendees(event.status, &event.attendees);
        }
        (event, occurrence)
    }
}

/// One teammate's out-of-office occurrence, read from the projection their
/// own connected primary calendar synced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamOutOfOffice {
    /// Macro user who is out of office.
    pub owner_id: String,
    /// The teammate's calendar event entity id.
    pub event_id: Uuid,
    /// RFC 5545 UID, used to collapse the same event synced through more
    /// than one of the teammate's connected inboxes.
    pub ical_uid: String,
    /// Stable key of this occurrence within the event.
    pub occurrence_key: String,
    /// Event title. `None` once visibility policy withholds it.
    pub title: Option<String>,
    /// Stored event visibility backing the title policy.
    pub visibility: EventVisibility,
    /// Occurrence time span.
    pub time: EventTime,
    /// Raw RFC 5545 recurrence properties of the series, empty for a one-off
    /// absence.
    pub recurrence_lines: Vec<String>,
}

/// One mentioned event to resolve for a requester's mention preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarMentionRequestItem {
    /// Mentioned calendar event entity id, possibly another user's projection.
    pub event_id: Uuid,
    /// Occurrence the mention points at, when it targets one instance.
    pub occurrence_key: Option<String>,
}

/// Resolution of one mentioned calendar event for a requester.
///
/// Event entities are per-owner projections of a meeting, so a mention from
/// another attendee resolves through the shared iCalendar UID to the
/// requester's own copy. Another user's row is exposed only when it was
/// explicitly shared with a channel the requester belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarMentionPreview {
    /// The requester holds a live copy of the meeting on a visible calendar,
    /// or the mentioned copy was shared with one of their channels.
    Accessible(Box<CalendarMentionEvent>),
    /// The event exists but is on no calendar the requester can see.
    NoAccess,
    /// No live event has this id.
    DoesNotExist,
}

/// Meeting-level fields shown in a calendar event mention preview, taken from
/// the requester's own projection of the meeting, or — when the requester has
/// none — from the mentioned projection a channel they belong to was given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct CalendarMentionEvent {
    /// The requester's own event entity for the mentioned meeting. Differs
    /// from the mentioned id when the mention came from another attendee.
    /// Absent when the meeting is on none of the requester's calendars and
    /// they see it only because it was shared with one of their channels:
    /// that preview is read-only and there is no event of theirs to open.
    pub viewer_event_id: Option<Uuid>,
    /// How the requester holds the meeting through `viewer_event_id`; absent
    /// exactly when that is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer_copy: Option<CalendarMentionViewerCopy>,
    /// The calendars holding `viewer_event_id`, the canonical copy's first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub viewer_calendar_ids: Vec<Uuid>,
    /// Display title.
    pub title: String,
    /// Provider description, plain text or HTML, truncated for the preview.
    /// Clients must sanitize it before rendering.
    pub description: Option<String>,
    /// Time of the previewed instance: the requested occurrence when it
    /// exists, else the next upcoming one, else the latest past one, else the
    /// series start.
    pub time: EventTime,
    /// Key of the previewed instance, absent when no occurrence is
    /// materialized.
    pub occurrence_key: Option<String>,
    /// Whether the event repeats.
    pub is_recurring: bool,
    /// Location label, when set.
    pub location: Option<String>,
    /// Organizer email.
    pub organizer_email: Option<String>,
    /// Organizer display name.
    pub organizer_name: Option<String>,
    /// Number of attendees on the previewed copy.
    pub attendee_count: usize,
    /// Entity update time of the previewed copy.
    pub updated_at: DateTime<Utc>,
    /// For a channel-shared preview, whether the person who shared it can
    /// add the requester as a guest. Always false for the requester's own
    /// copy.
    #[serde(default)]
    pub can_request_to_join: bool,
    /// For a channel-shared preview, the requester's request to join, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join_request_status: Option<super::join_requests::CalendarJoinRequestStatus>,
}

/// How a requester holds a mentioned meeting on their own calendar, decided
/// by the copy's own inbox, the way viewer capabilities decide organizer and
/// guest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CalendarMentionViewerCopy {
    /// A snapshot of a shared meeting: a private copy that does not update.
    Snapshot,
    /// A real invitation: the copy's inbox is a guest, not the organizer.
    Invitation,
    /// Any other copy, such as one the requester organizes or a delegated
    /// inbox's.
    Event,
}

impl CalendarMentionViewerCopy {
    /// Classify a copy from what its row says about the copy's own inbox.
    pub fn classify(is_snapshot: bool, inbox_organizes: bool, inbox_attends: bool) -> Self {
        if is_snapshot {
            Self::Snapshot
        } else if inbox_attends && !inbox_organizes {
            Self::Invitation
        } else {
            Self::Event
        }
    }
}

/// Inclusive/exclusive viewport range for occurrence queries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OccurrenceRange {
    /// Inclusive UTC start.
    pub starts_at: DateTime<Utc>,
    /// Exclusive UTC end.
    pub ends_at: DateTime<Utc>,
    /// Inclusive local date start used for all-day overlap.
    pub start_date: NaiveDate,
    /// Exclusive local date end used for all-day overlap.
    pub end_date: NaiveDate,
}

/// Aggregate ingestion state across every calendar account visible to a
/// requester, letting clients render progressively while sources build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub enum CalendarSyncStatus {
    /// At least one visible calendar account is still ingesting.
    Syncing,
    /// Every visible calendar account has finished its latest sync.
    Ready,
}

/// Why a calendar's latest sync attempt failed, while none has succeeded since.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CalendarSyncFailure {
    /// The provider or Macro may recover by itself; until it does, the
    /// calendar's stored events stop taking changes.
    Transient,
    /// The provider refused for a reason a retry will not fix.
    Permanent,
    /// The grant is gone: nothing syncs or writes until the user reconnects.
    ReauthRequired,
}

/// How current one visible calendar's stored events are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarFreshness {
    /// Persisted Macro calendar identifier.
    pub calendar_id: Uuid,
    /// When the calendar's next routine sync was due: its last successful
    /// sync, which Macro repeats every few minutes, or a day after it for a
    /// system calendar synced daily (see [`SYSTEM_CALENDAR_SYNC_INTERVAL`]).
    /// `None` before its first sync finished.
    pub refresh_due_at: Option<DateTime<Utc>>,
    /// The latest attempt's failure, from the calendar or its whole account.
    pub failure: Option<CalendarSyncFailure>,
}

/// How current a requester's calendar data is, for a reader that must not
/// read stale or missing data as free time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalendarSyncHealth {
    /// Every calendar `list_visible_calendars` returns.
    pub calendars: Vec<CalendarFreshness>,
    /// Connected inboxes whose first sync has not listed a calendar yet, so
    /// whose calendars, which count toward busy time by default, are unknown.
    pub unlisted_inboxes: Vec<Uuid>,
}

impl OccurrenceRange {
    /// Construct the bounded history/future window maintained by sync jobs.
    pub fn historical_sync(now: DateTime<Utc>) -> Self {
        let starts_at = now - chrono::Duration::days(365);
        let ends_at = now + chrono::Duration::days(730);
        Self {
            starts_at,
            ends_at,
            start_date: starts_at.date_naive(),
            end_date: ends_at.date_naive(),
        }
    }

    /// Construct the quantized window sync jobs maintain.
    ///
    /// The future edge rounds `now + 730d` up to the next month boundary, so
    /// the requested horizon only advances once a month instead of drifting
    /// with every poll and forcing needless coverage work. It always covers
    /// [`Self::historical_sync`], the window the read path accepts.
    pub fn maintenance_horizon(now: DateTime<Utc>) -> Self {
        let starts_at = now - chrono::Duration::days(365);
        let ends_at = month_ceil(now + chrono::Duration::days(730));
        Self {
            starts_at,
            ends_at,
            start_date: starts_at.date_naive(),
            end_date: ends_at.date_naive(),
        }
    }

    /// Construct this month and next, the part of the window a user looks at
    /// first, which an Outlook calendar's first import lists before the rest.
    ///
    /// Months are UTC, as every sync window is, padded by a day on each side
    /// so the user's own month is inside it in any time zone.
    pub fn near_window(now: DateTime<Utc>) -> Self {
        let starts_at = month_floor(now) - chrono::Duration::days(1);
        let ends_at = month_ceil(month_ceil(now)) + chrono::Duration::days(1);
        Self {
            starts_at,
            ends_at,
            start_date: starts_at.date_naive(),
            end_date: ends_at.date_naive(),
        }
    }

    /// Return whether this viewport is covered by the occurrence window
    /// materialized by the ingestion pipelines.
    pub fn is_materialized_at(&self, now: DateTime<Utc>) -> bool {
        let materialized = Self::historical_sync(now);
        self.starts_at >= materialized.starts_at
            && self.ends_at <= materialized.ends_at
            && self.start_date >= materialized.start_date
            && self.end_date <= materialized.end_date
    }

    /// Validate the range and cap it to prevent accidental unbounded scans.
    pub fn is_valid(&self) -> bool {
        self.ends_at > self.starts_at
            && self.end_date > self.start_date
            && self.ends_at - self.starts_at <= chrono::Duration::days(370)
            && self.end_date - self.start_date <= chrono::Duration::days(370)
    }

    /// Validate the larger bounded window maintained by historical sync,
    /// including the month of quantization padding on the future edge.
    pub fn is_valid_for_backfill(&self) -> bool {
        self.ends_at > self.starts_at
            && self.end_date > self.start_date
            && self.ends_at - self.starts_at <= chrono::Duration::days(1130)
            && self.end_date - self.start_date <= chrono::Duration::days(1130)
    }
}

fn month_ceil(instant: DateTime<Utc>) -> DateTime<Utc> {
    use chrono::Datelike;

    let date = instant.date_naive();
    let (year, month) = if date.month() == 12 {
        (date.year() + 1, 1)
    } else {
        (date.year(), date.month() + 1)
    };
    NaiveDate::from_ymd_opt(year, month, 1)
        .expect("first day of a month is valid")
        .and_hms_opt(0, 0, 0)
        .expect("midnight is a valid time")
        .and_utc()
}

fn month_floor(instant: DateTime<Utc>) -> DateTime<Utc> {
    use chrono::Datelike;

    instant
        .date_naive()
        .with_day(1)
        .expect("first day of a month is valid")
        .and_hms_opt(0, 0, 0)
        .expect("midnight is a valid time")
        .and_utc()
}

#[cfg(test)]
mod test;

/// Provider identity for an event source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderEventSource {
    /// Explicit Macro-owned automatic invitation decline policy.
    pub automatic_decline: Option<AutomaticDeclinePolicy>,
    /// Credential binding that authorized this echo (Microsoft only).
    pub binding: Option<CalendarGrantBinding>,
    /// Connected inbox whose grant exposed this event.
    pub email_link_id: Uuid,
    /// Calendar account.
    pub account_id: Uuid,
    /// Calendar containing the source event.
    pub calendar_id: Uuid,
    /// Calendar role observed for this account before the provider request.
    /// Never substitute a newer stored role when persisting its response.
    pub observed_access_role: Option<String>,
    /// Opaque provider event identifier.
    pub provider_event_id: String,
    /// Provider recurring master identifier for an instance.
    pub provider_recurring_event_id: Option<String>,
    /// Provider entity tag.
    pub provider_etag: Option<String>,
    /// Raw provider payload.
    pub raw_payload: serde_json::Value,
}

/// Source-specific metadata attached to a canonical event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarEventSource {
    /// Event fetched from Google Calendar.
    Google(ProviderEventSource),
    /// Event fetched from Microsoft Outlook Calendar.
    Outlook(ProviderEventSource),
}

impl CalendarEventSource {
    /// Stable provider discriminator stored on calendar sources.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Google(_) => "google",
            Self::Outlook(_) => "outlook",
        }
    }
    /// Provider identity and raw source facts, independent of its transport.
    pub fn details(&self) -> &ProviderEventSource {
        match self {
            Self::Google(source) | Self::Outlook(source) => source,
        }
    }
    /// Mutable source facts used when constructing a normalized projection.
    pub fn details_mut(&mut self) -> &mut ProviderEventSource {
        match self {
            Self::Google(source) | Self::Outlook(source) => source,
        }
    }
}

/// Provider selected from the persisted calendar account and email binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
pub enum CalendarProvider {
    /// Google Calendar attached to a Gmail grant.
    Google,
    /// Microsoft Graph calendar attached to an Outlook grant.
    Outlook,
}
impl CalendarProvider {
    /// Parse the owning email domain's stored provider discriminator.
    pub fn from_link(value: &str) -> Option<Self> {
        match value {
            "GMAIL" => Some(Self::Google),
            "OUTLOOK" => Some(Self::Outlook),
            _ => None,
        }
    }
    /// Discriminator used by the authentication service's provider cache.
    pub fn link_provider(self) -> &'static str {
        match self {
            Self::Google => "GMAIL",
            Self::Outlook => "OUTLOOK",
        }
    }
}

/// Event plus source and materialized projections to persist atomically.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarEventUpsert {
    /// Canonical event.
    pub event: CalendarEvent,
    /// Source that produced the update.
    pub source: CalendarEventSource,
    /// Recurrence overrides.
    pub overrides: Vec<CalendarEventOverride>,
    /// Materialized instances within the maintained horizon.
    pub occurrences: Vec<CalendarOccurrence>,
}

/// Stable identity of one provider calendar targeted by a sync or mutation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderCalendarTarget {
    /// Exact credential binding required by Microsoft.
    pub binding: Option<CalendarGrantBinding>,
    /// Provider selected by the authorized calendar account.
    pub provider: CalendarProvider,
    /// Macro user who owns the resulting entities.
    pub owner_id: String,
    /// Connected inbox whose grant authorizes the request.
    pub email_link_id: Uuid,
    /// Calendar account persisted for the connected inbox.
    pub account_id: Uuid,
    /// Persisted Macro calendar identifier.
    pub calendar_id: Uuid,
    /// Provider calendar identifier used in API paths.
    pub provider_calendar_id: String,
    /// Calendar role captured before this target is sent to the provider.
    pub observed_access_role: Option<String>,
    /// Whether the provider role prohibits event mutation.
    pub is_read_only: bool,
    /// Occurrence window to materialize.
    pub range: OccurrenceRange,
}

/// An attendee supplied to a user-initiated event mutation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarAttendeeInput {
    /// Attendee email address.
    pub email: String,
    /// Whether attendance is optional.
    pub is_optional: bool,
    /// RSVP to write for this attendee. `None` leaves the provider default.
    pub response_status: Option<AttendeeResponseStatus>,
}

/// User-supplied fields for a new provider event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarEventDraft {
    /// Optional stable creation identity for callers with durable retry state.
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
    /// Raw RFC 5545 recurrence properties (`RRULE`, `RDATE`, `EXDATE`).
    pub recurrence_lines: Vec<String>,
    /// Event visibility.
    pub visibility: Option<EventVisibility>,
    /// Availability behavior.
    pub transparency: Option<EventTransparency>,
    /// Reminder configuration; `None` keeps the provider default.
    pub reminders: Option<EventReminders>,
    /// Conference to attach on creation. `None` creates the event without one.
    pub conference: Option<ConferenceChange>,
    /// Out-of-office properties. `Some` creates the event as a Google
    /// out-of-office status event (primary calendar only, timed, no
    /// attendees); `None` creates a regular event.
    pub out_of_office: Option<OutOfOfficeProperties>,
    /// What guests may do. `None` keeps Google's defaults.
    pub guest_policy: Option<GuestPolicy>,
}

/// User-supplied changes to an existing provider event. `None` fields are
/// left untouched at the provider; `Some` fields replace the stored value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalendarEventPatch {
    /// Replacement title.
    pub title: Option<String>,
    /// Replacement description; an empty string clears it.
    pub description: Option<String>,
    /// Replacement location; an empty string clears it.
    pub location: Option<String>,
    /// Replacement time.
    pub time: Option<EventTime>,
    /// Replacement attendee list.
    pub attendees: Option<Vec<CalendarAttendeeInput>>,
    /// Replacement recurrence properties; an empty list clears them.
    pub recurrence_lines: Option<Vec<String>>,
    /// Replacement visibility.
    pub visibility: Option<EventVisibility>,
    /// Replacement transparency.
    pub transparency: Option<EventTransparency>,
    /// Replacement reminder configuration.
    pub reminders: Option<EventReminders>,
    /// Conference change to apply; `None` leaves the conference untouched.
    pub conference: Option<ConferenceChange>,
    /// Replacement out-of-office properties, applied only to an event that is
    /// already out-of-office — the provider event type is immutable. `None`
    /// leaves them untouched.
    pub out_of_office: Option<OutOfOfficeProperties>,
    /// Replacement guest policy; only the organizer of a Google event may
    /// change it.
    pub guest_policy: Option<GuestPolicy>,
}

impl CalendarEventPatch {
    /// Whether the patch changes anything at all.
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    /// Whether the patch changes the meeting itself rather than only what
    /// the provider keeps on each copy: reminders and availability.
    pub fn reaches_meeting(&self) -> bool {
        let Self {
            title,
            description,
            location,
            time,
            attendees,
            recurrence_lines,
            visibility,
            transparency: _,
            reminders: _,
            conference,
            out_of_office,
            guest_policy,
        } = self;
        title.is_some()
            || description.is_some()
            || location.is_some()
            || time.is_some()
            || attendees.is_some()
            || recurrence_lines.is_some()
            || visibility.is_some()
            || conference.is_some()
            || out_of_office.is_some()
            || guest_policy.is_some()
    }
}

/// The stored details of an event or one of its occurrences: what every
/// guest shares and only those who may modify the event change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventDetails {
    /// Display title.
    pub title: String,
    /// Event body.
    pub description: Option<String>,
    /// Location label.
    pub location: Option<String>,
    /// Event visibility.
    pub visibility: EventVisibility,
    /// Timed or all-day shape. `None` for an occurrence whose time is not
    /// stored, outside the materialized window.
    pub time: Option<EventTime>,
    /// Raw RFC 5545 recurrence properties of the series.
    pub recurrence_lines: Vec<String>,
    /// Whether a conference is attached.
    pub has_conference: bool,
}

/// OAuth identity used to mint an access token for a connected inbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarLinkTokenIdentity {
    /// Exact mailbox/grant generations required by Microsoft credentials.
    pub binding: Option<CalendarGrantBinding>,
    /// FusionAuth user holding the refresh token.
    pub fusionauth_user_id: String,
    /// Connected inbox address.
    pub email_address: String,
    /// Provider discriminator stored on the link.
    pub provider: CalendarProvider,
}

/// Immutable authorization snapshot for a Microsoft calendar request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarGrantBinding {
    /// Owning connected inbox.
    pub link_id: Uuid,
    /// Current mailbox custody/synchronization generation.
    pub sync_generation: i64,
    /// Current credential grant generation.
    pub grant_generation: i64,
}

/// Everything a user mutation needs to address an event at its provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarEventMutationTarget {
    /// Macro entity identifier.
    pub event_id: Uuid,
    /// Whether the addressed copy's calendar prohibits mutation.
    pub is_read_only: bool,
    /// Google event identifier of the addressed provider copy: the one on
    /// the requested calendar, else the canonical source.
    pub provider_event_id: String,
    /// Recurring master identifier when the stored source is an instance.
    pub provider_recurring_event_id: Option<String>,
    /// Provider calendar identity for the mutation request.
    pub owner_id: String,
    /// Connected inbox whose grant authorizes the request.
    pub email_link_id: Uuid,
    /// Calendar account persisted for the connected inbox.
    pub account_id: Uuid,
    /// Persisted Macro calendar identifier.
    pub calendar_id: Uuid,
    /// Provider calendar identifier used in API paths.
    pub provider_calendar_id: String,
    /// This account's role on the addressed calendar before the provider call.
    pub observed_access_role: Option<String>,
    /// Grant of the connected inbox this calendar belongs to.
    pub token_identity: CalendarLinkTokenIdentity,
    /// The clicker's owned inboxes. `None` when they own none.
    pub actor: Option<ActorInboxes>,
    /// Organizer email stored on the entity.
    pub organizer_email: Option<String>,
    /// What the organizer lets guests do, as stored on the entity.
    pub guest_policy: GuestPolicy,
    /// Whether the entity is a snapshot of a shared meeting.
    pub is_snapshot: bool,
    /// Another writable calendar of the copy's inbox that holds the
    /// organizer's own copy, as when the inbox is invited to an event made
    /// on its secondary calendar. Changes only the organizer may make go
    /// through that copy, as in Google's own client.
    pub organizer_copy_calendar_id: Option<Uuid>,
}

impl CalendarEventMutationTarget {
    /// The actor's directly owned inbox the addressed copy syncs through:
    /// organizer and guest-invite policy on update and invite currently check
    /// direct ownership only. `None` when the actor does not directly own it.
    pub fn copy_inbox(&self) -> Option<&OwnedInbox> {
        self.actor.as_ref()?.own_inbox(self.email_link_id)
    }

    /// Provider identifier the mutation must address: the recurring master
    /// when the stored source is an expanded instance acting as canonical.
    pub fn master_provider_event_id(&self) -> &str {
        self.provider_recurring_event_id
            .as_deref()
            .unwrap_or(&self.provider_event_id)
    }

    /// The stored source's own provider identifier when it is an expanded
    /// instance standing in for its master.
    pub fn stand_in_provider_event_id(&self) -> Option<&str> {
        self.provider_recurring_event_id
            .as_ref()
            .map(|_| self.provider_event_id.as_str())
    }

    /// Build the provider target for a mutation over the supplied window.
    pub fn provider_target(&self, range: OccurrenceRange) -> ProviderCalendarTarget {
        ProviderCalendarTarget {
            binding: self.token_identity.binding,
            provider: self.token_identity.provider,
            owner_id: self.owner_id.clone(),
            email_link_id: self.email_link_id,
            account_id: self.account_id,
            calendar_id: self.calendar_id,
            provider_calendar_id: self.provider_calendar_id.clone(),
            observed_access_role: self.observed_access_role.clone(),
            is_read_only: self.is_read_only,
            range,
        }
    }
}

/// One of the requester's copies of a meeting: the event held through one of
/// their own or linked inboxes under the meeting's iCalendar UID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeetingCopy {
    /// The copy's event id.
    pub event_id: Uuid,
    /// Address of the inbox holding the copy.
    pub inbox: String,
    /// Whether that inbox organizes the meeting.
    pub organizes: bool,
    /// Whether that inbox is on the meeting's guest list.
    pub attends: bool,
}

/// A calendar visible to a requester, listed for pickers and filters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct VisibleCalendar {
    /// Calendar provider, for display and reconnect routing.
    pub provider: CalendarProvider,
    /// Provider features available on this actual calendar.
    pub capabilities: CalendarCapabilities,
    /// Persisted Macro calendar identifier.
    pub id: Uuid,
    /// Connected inbox that syncs this calendar.
    pub email_link_id: Uuid,
    /// Connected inbox address, for grouping in multi-inbox pickers.
    pub email_address: String,
    /// Provider display name.
    pub name: String,
    /// Provider color.
    pub color: Option<String>,
    /// The requester's own color for this calendar, as lowercase `#rrggbb`,
    /// shown instead of [`Self::color`]. Each viewer chooses their own, and
    /// provider sync never changes it.
    #[serde(default)]
    pub custom_color: Option<String>,
    /// Whether this is its account's primary calendar.
    pub is_primary: bool,
    /// Whether the grant can create and modify events on this calendar.
    pub is_writable: bool,
    /// Whether the account subscribes to this calendar as a feed: Google's
    /// system calendars (holidays, birthdays), and calendars added by URL in
    /// Google or subscribed from the web in Outlook.
    pub is_subscription: bool,
    /// Whether this calendar counts toward the requester's busy time: their
    /// setting in Settings → Calendar, on by default for every calendar.
    /// The nearest thing to "this is the requester's own": a provider's
    /// access role only says what they may do, on a colleague's calendar too.
    #[serde(default = "counts_toward_availability_by_default")]
    pub contributes_to_availability: bool,
    /// A persistent sync failure isolated to this calendar, surfaced so the
    /// settings row can badge it. `None` while the calendar is syncing
    /// normally or a failure has not yet crossed the persistence threshold.
    pub sync_error: Option<String>,
    /// Default reminders applied to events that keep `useDefault`.
    pub default_reminders: Vec<EventReminderOverride>,
}

/// A reply that omits the setting must not free the user's time.
fn counts_toward_availability_by_default() -> bool {
    true
}

impl VisibleCalendar {
    /// Persistent sync errors and uncertain automatic replies require attention.
    pub fn sync_issue(
        error: Option<String>,
        failures: i32,
        unconfirmed_reply: bool,
    ) -> Option<String> {
        if unconfirmed_reply {
            Some("An automatic invitation reply could not be confirmed. Check the invitation in Outlook before replying again.".into())
        } else {
            error.filter(|_| failures >= CALENDAR_SYNC_FAILURE_BADGE_THRESHOLD)
        }
    }
}

/// Actual provider capabilities used by calendar editors.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
pub struct CalendarCapabilities {
    /// Meeting system available for new conferences, when any.
    pub conference_provider: Option<ConferenceProvider>,
    /// Whether an existing conference can be detached.
    pub remove_conference: bool,
    /// Whether event-level automatic invitation declines are supported.
    pub auto_decline: bool,
    /// Whether email reminders are delivered by the provider or Macro.
    pub email_reminders: bool,
    /// Whether arbitrary RFC 5545 recurrence properties can be written.
    pub custom_recurrence: bool,
    /// Whether an attendee can reset their RSVP to unanswered.
    pub reset_rsvp: bool,
    /// Whether the organizer can set what guests may do.
    pub guest_policy: bool,
}
impl CalendarCapabilities {
    /// Google Calendar's established editor capabilities.
    pub fn google() -> Self {
        Self {
            conference_provider: Some(ConferenceProvider::GoogleMeet),
            remove_conference: true,
            auto_decline: true,
            email_reminders: true,
            custom_recurrence: true,
            reset_rsvp: true,
            guest_policy: true,
        }
    }
    /// Outlook capabilities depend on the calendar's conferencing entitlement.
    pub fn outlook(teams: bool) -> Self {
        Self {
            conference_provider: teams.then_some(ConferenceProvider::MicrosoftTeams),
            remove_conference: false,
            auto_decline: true,
            email_reminders: true,
            custom_recurrence: false,
            reset_rsvp: false,
            guest_policy: false,
        }
    }
}

/// The writable calendar a new user-created event lands in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarCreationTarget {
    /// Macro user who will own the created entity.
    pub owner_id: String,
    /// Connected inbox whose grant authorizes the request.
    pub email_link_id: Uuid,
    /// Calendar account persisted for the connected inbox.
    pub account_id: Uuid,
    /// Persisted Macro calendar identifier.
    pub calendar_id: Uuid,
    /// Provider calendar identifier used in API paths.
    pub provider_calendar_id: String,
    /// This account's role on the addressed calendar before the provider call.
    pub observed_access_role: Option<String>,
    /// Whether the provider role prohibits event creation.
    pub is_read_only: bool,
    /// Whether this is its account's primary calendar. Out-of-office events
    /// can only be created here.
    pub is_primary: bool,
    /// Grant of the connected inbox this calendar belongs to.
    pub token_identity: CalendarLinkTokenIdentity,
    /// The clicker's owned inboxes. `None` when they own none.
    pub actor: Option<ActorInboxes>,
}

impl CalendarCreationTarget {
    /// Build the provider target for a creation over the supplied window.
    pub fn provider_target(&self, range: OccurrenceRange) -> ProviderCalendarTarget {
        ProviderCalendarTarget {
            binding: self.token_identity.binding,
            provider: self.token_identity.provider,
            owner_id: self.owner_id.clone(),
            email_link_id: self.email_link_id,
            account_id: self.account_id,
            calendar_id: self.calendar_id,
            provider_calendar_id: self.provider_calendar_id.clone(),
            observed_access_role: self.observed_access_role.clone(),
            is_read_only: self.is_read_only,
            range,
        }
    }
}

/// Persisted state needed to choose an incremental or full provider sync.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredGoogleCalendar {
    /// Persisted Macro calendar identifier.
    pub id: Uuid,
    /// Calendar metadata changed and may invalidate teammate OOO projections.
    pub team_ooo_changed: bool,
    /// Last provider continuation token successfully committed for this calendar.
    pub sync_token: Option<String>,
    /// Exact recurrence window materialized by the last full snapshot.
    pub materialized_range: Option<OccurrenceRange>,
    /// When this calendar's sync state last committed, if ever.
    pub synced_at: Option<DateTime<Utc>>,
    /// Expiry of the active push notification channel, when one exists.
    pub watch_expires_at: Option<DateTime<Utc>>,
    /// When the provider last refused a push channel for this calendar.
    pub watch_unsupported_at: Option<DateTime<Utc>>,
}

/// Renew a channel whenever less than this much lifetime remains, so every
/// poll cycle has several chances before expiry.
pub const WATCH_RENEWAL_THRESHOLD: chrono::Duration = chrono::Duration::hours(12);

/// How long a provider refusal to push for a calendar suppresses further
/// watch attempts. Google refuses read-only feeds such as holiday and shared
/// group calendars on every call, so retrying each poll only produces noise;
/// the occasional re-probe notices a calendar that has since become watchable.
pub const WATCH_UNSUPPORTED_RETRY_INTERVAL: chrono::Duration = chrono::Duration::days(7);

/// How often Google's own read-only system calendars (holidays, birthdays)
/// are synced. Their content changes on the order of once a year, and Google
/// chronically resets their sync tokens, turning every poll into a full
/// snapshot; a daily cadence keeps them fresh without that churn. An Outlook
/// mailbox's own read-only calendars (`OutlookCalendar::is_system`) follow
/// it too, since without a delta every round re-reads all their events.
pub const SYSTEM_CALENDAR_SYNC_INTERVAL: chrono::Duration = chrono::Duration::hours(24);

/// Consecutive isolated sync failures a calendar must accumulate before its
/// error surfaces to the user. A one-off transient failure clears on the next
/// successful poll, so only a persistent failure earns a settings-row badge.
pub const CALENDAR_SYNC_FAILURE_BADGE_THRESHOLD: i32 = 3;

/// The id suffix of Google's shared system calendars (holidays, birthdays).
pub const GOOGLE_SYSTEM_CALENDAR_SUFFIX: &str = "@group.v.calendar.google.com";

/// The id suffix Google mints for a calendar added by URL.
pub const GOOGLE_CALENDAR_ADDED_BY_URL_SUFFIX: &str = "@import.calendar.google.com";

/// Whether a provider calendar is one of Google's shared system calendars
/// (`en.usa#holiday@group.v.calendar.google.com` and friends) rather than a
/// calendar a person maintains.
pub fn is_system_calendar(provider_calendar_id: &str) -> bool {
    provider_calendar_id.ends_with(GOOGLE_SYSTEM_CALENDAR_SUFFIX)
}

/// Whether a provider calendar is one Google lists as a subscription: one of
/// its system calendars, or a calendar added by URL (Other calendars → From
/// URL), whose id Google mints
/// under `@import.calendar.google.com`. Google documents neither suffix; they
/// are what its calendar list returns. A calendar added by URL is a
/// subscription whatever access role Google reports for it.
pub fn is_google_subscription(provider_calendar_id: &str) -> bool {
    is_system_calendar(provider_calendar_id)
        || provider_calendar_id.ends_with(GOOGLE_CALENDAR_ADDED_BY_URL_SUFFIX)
}

/// Deployment configuration enabling Google push notification channels.
#[derive(Clone, PartialEq, Eq)]
pub struct GoogleWatchConfig {
    /// Public HTTPS address Google delivers notifications to.
    pub address: String,
    /// Shared verification token echoed back on every notification.
    pub token: String,
}

impl std::fmt::Debug for GoogleWatchConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GoogleWatchConfig")
            .field("address", &self.address)
            .field("token", &"<redacted>")
            .finish()
    }
}

/// An active Google push notification channel for one calendar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoogleWatchChannel {
    /// Client-minted channel identifier.
    pub channel_id: Uuid,
    /// Provider-assigned resource identifier required to stop the channel.
    pub resource_id: String,
    /// Provider-assigned channel expiry.
    pub expires_at: DateTime<Utc>,
}

/// How the provider adapter must reconcile one calendar this run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoogleSyncPlan {
    /// Rebuild the complete bounded snapshot: no continuation token was
    /// committed or persisted coverage misses requested history.
    FullSnapshot,
    /// Apply the change feed, then materialize only the uncovered tail.
    ExtendTail {
        /// Exclusive instant where persisted coverage ends.
        from: DateTime<Utc>,
        /// Exclusive local date where persisted all-day coverage ends.
        from_date: NaiveDate,
    },
    /// Apply the change feed; persisted coverage already spans the request.
    Incremental,
    /// Finish expanding an already enumerated feed before advancing its token.
    Resume(Box<GoogleSeriesCheckpoint>),
}

/// Durable work for one account round. A newly scheduled job starts with `{}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GoogleBackfillCursor {
    /// Consecutive deliveries stopped by the gate without durable progress.
    pub deferrals: u32,
    /// A successful calendar commit can clear a request-limit badge.
    pub recovering: bool,
    /// Unfinished change feed, if the gate interrupted series expansion.
    pub series: Option<Box<GoogleSeriesCheckpoint>>,
}

/// Only identifiers and commit metadata survive a deferral. Event bodies
/// already went through the normal fenced writes or will be read afresh.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoogleSeriesCheckpoint {
    /// Calendar whose feed was interrupted.
    pub calendar_id: Uuid,
    /// Provider list key for visiting the interrupted calendar first.
    pub provider_calendar_id: String,
    /// Upserts already written, counted once when this feed commits.
    pub written: usize,
    /// Token the feed started from, invalidated by a coverage or role reset.
    pub sync_token: String,
    /// Token to publish only after the remaining series and deletions land.
    pub next_sync_token: String,
    /// Master id to iCalUID, needed when only guest occurrences survive.
    pub remaining: BTreeMap<String, Option<String>>,
    /// Tombstones held until the whole feed commits.
    pub cancelled: Vec<String>,
    /// Coverage to publish if this feed extended the tail.
    pub materialized_range: Option<OccurrenceRange>,
}

impl StoredGoogleCalendar {
    /// Whether this calendar's push channel should be opened or renewed now.
    pub fn needs_watch_renewal(&self, now: DateTime<Utc>) -> bool {
        if self
            .watch_unsupported_at
            .is_some_and(|refused_at| refused_at > now - WATCH_UNSUPPORTED_RETRY_INTERVAL)
        {
            return false;
        }
        self.watch_expires_at
            .is_none_or(|expires_at| expires_at < now + WATCH_RENEWAL_THRESHOLD)
    }

    /// Choose how the adapter must reconcile this calendar for a requested
    /// window, keeping full rebuilds for lost tokens or uncovered history
    /// and extending decayed future coverage incrementally.
    pub fn sync_plan(&self, requested: &OccurrenceRange) -> GoogleSyncPlan {
        let Some(materialized) = &self.materialized_range else {
            return GoogleSyncPlan::FullSnapshot;
        };
        if self.sync_token.is_none()
            || materialized.starts_at > requested.starts_at
            || materialized.start_date > requested.start_date
        {
            return GoogleSyncPlan::FullSnapshot;
        }
        if materialized.ends_at < requested.ends_at || materialized.end_date < requested.end_date {
            return GoogleSyncPlan::ExtendTail {
                from: materialized.ends_at,
                from_date: materialized.end_date,
            };
        }
        GoogleSyncPlan::Incremental
    }
}

/// Series that could not finish in this request window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeferredGoogleSeries {
    /// This delivery advanced past a master, including a deleted one.
    pub advanced: bool,
    /// Unfinished masters and their known iCalUIDs.
    pub remaining: BTreeMap<String, Option<String>>,
    /// Delay suggested by the request gate.
    pub retry_after: Option<std::time::Duration>,
}

/// Normalized result of one provider calendar's incremental poll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoogleEventSyncBatch {
    /// A partial batch may write its upserts, but cannot commit this calendar.
    pub deferred: Option<DeferredGoogleSeries>,
    /// Valid events normalized from the current bounded snapshot.
    pub upserts: Vec<CalendarEventUpsert>,
    /// Provider master identifiers observed in a complete bounded snapshot.
    ///
    /// `None` means the continuation token reported no relevant change and no
    /// destructive snapshot reconciliation may run.
    pub observed_provider_event_ids: Option<Vec<String>>,
    /// Provider continuation token to persist only with the fenced sync.
    pub next_sync_token: String,
    /// Range rebuilt by this batch, or `None` for a token-only no-op poll.
    pub materialized_range: Option<OccurrenceRange>,
    /// Provider event identifiers the change feed reported cancelled.
    ///
    /// Applied even when no full snapshot ran, so incremental polls can
    /// retire sources without a destructive account sweep. A recurring
    /// master's identifier also retires its expanded instances.
    pub cancelled_provider_event_ids: Vec<String>,
}

/// Durable state committed for one calendar as soon as its poll completes,
/// so a later calendar's failure cannot discard this calendar's progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoogleCalendarSyncSnapshot {
    /// Persisted Macro calendar identifier.
    pub calendar_id: Uuid,
    /// Provider continuation token returned by the successful poll.
    pub next_sync_token: String,
    /// Provider event identifiers observed when a full snapshot ran.
    pub observed_provider_event_ids: Option<Vec<String>>,
    /// Exact occurrence range rebuilt by a full snapshot.
    pub materialized_range: Option<OccurrenceRange>,
    /// Provider event identifiers the change feed reported cancelled.
    pub cancelled_provider_event_ids: Vec<String>,
}

/// A guest copy of a meeting whose stored guest policy changed to follow
/// the organizer's copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlignedGuestCopy {
    /// The copy's entity.
    pub event_id: Uuid,
    /// The copy's owner.
    pub owner_id: String,
    /// The inbox the copy syncs through.
    pub email_link_id: Uuid,
}

/// What one Google backfill run changed, for change-driven notifications.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoogleBackfillRunReport {
    /// A source, calendar, or failed coverage check may have changed OOO access.
    pub team_ooo_changed: bool,
    /// Events written through the ingestion upsert this run.
    pub events_upserted: usize,
    /// Those upserts that created or rewrote a row. A provider echo of what
    /// Macro already stored, such as the sync after a Macro write, is not one.
    pub events_changed: usize,
    /// Cancellation tombstones the change feed reported this run.
    pub cancellations_observed: usize,
    /// Events removed or rewritten because a source they relied on was
    /// retired: cancelled by a tombstone, unobserved by a full snapshot, or on
    /// a calendar the account no longer lists.
    pub events_retired: usize,
    /// Guest copies in other inboxes whose guest policy changed to follow an
    /// organizer's copy this run wrote; their viewers need a refresh too.
    pub aligned_copies: Vec<AlignedGuestCopy>,
}

impl GoogleBackfillRunReport {
    /// Whether the run plausibly changed the local projection. Quiet
    /// token-only polls report nothing and skip client notifications, and so
    /// does a run that only read back what Macro had already stored: an
    /// unchanged upsert, or a tombstone for a source already gone.
    pub fn changed(&self) -> bool {
        self.team_ooo_changed || self.events_changed > 0 || self.events_retired > 0
    }
}

/// Realtime signal that a connected inbox's calendar projection changed.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum RefreshCalendarEvent {
    /// A sync run committed changes for `link_id`; viewers should refetch.
    #[serde(rename_all = "snake_case")]
    Synced {
        /// Connected inbox whose calendars changed.
        link_id: Uuid,
        /// False only when the run excludes changes to teammate OOO projections.
        team_ooo_changed: bool,
    },
    /// Team projections need refreshing after a sync or entitlement change.
    TeamSharingChanged {
        /// True for sharing changes and any possibly affected OOO projection.
        team_ooo_changed: bool,
    },
    /// The viewer's request to join a shared event was answered.
    JoinRequestAnswered {
        /// The shared event they asked to join.
        event_id: Uuid,
    },
}

/// Delivery channel of a reminder that Macro owns. Google email reminders
/// remain provider-owned; Outlook email reminders use Macro's notification service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReminderDeliveryMethod {
    /// In-app and push notification.
    #[default]
    Popup,
    /// Email delivered by Macro.
    Email,
}
impl ReminderDeliveryMethod {
    /// Stable persistence representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Popup => "popup",
            Self::Email => "email",
        }
    }
}

/// Identity of one scheduled reminder firing: an occurrence, an offset, and
/// the resolved instant. The instant is part of the identity so a moved event
/// is a different firing that alerts again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarReminderFiring {
    /// Delivery channel; old queued messages keep their popup behavior.
    #[serde(default)]
    pub method: ReminderDeliveryMethod,
    /// Owning event entity.
    pub event_id: Uuid,
    /// Stable occurrence key within the event.
    pub occurrence_key: String,
    /// Minutes before the occurrence start.
    pub minutes_before: i32,
    /// Resolved alert instant.
    pub fire_at: DateTime<Utc>,
}

/// A firing joined with everything its notification needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DueCalendarReminder {
    /// Verified connected mailbox owning the canonical calendar copy.
    pub email_address: String,
    /// The scheduled firing.
    pub firing: CalendarReminderFiring,
    /// Macro user the alert belongs to.
    pub owner_id: String,
    /// Event display title.
    pub title: String,
    /// The occurrence's time.
    pub time: EventTime,
    /// The zones its clock times could be shown in.
    pub time_zones: ReminderTimeZones,
    /// Whether the owner declined this occurrence; declined events alert
    /// nobody, matching Google's default.
    pub declined: bool,
}

/// One calendar reminder dispatch queue message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarReminderDispatchMessage {
    /// What the receiving worker must do.
    pub operation: CalendarReminderDispatchOperation,
}

impl CalendarReminderDispatchMessage {
    /// Build the fan-out message for one due firing.
    pub fn deliver(firing: CalendarReminderFiring) -> Self {
        Self {
            operation: CalendarReminderDispatchOperation::Deliver(firing),
        }
    }
}

/// The two kinds of work on the calendar reminder dispatch queue: the
/// minutely EventBridge tick, and one firing that a tick fanned out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CalendarReminderDispatchOperation {
    /// Find due firings and fan them out.
    Sweep,
    /// Deliver a single firing.
    Deliver(CalendarReminderFiring),
}

/// What one sweep dispatched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CalendarReminderSweepSummary {
    /// Firings fanned out for delivery.
    pub dispatched: usize,
}

/// Terminal result of handling one firing delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarReminderDeliveryOutcome {
    /// The notification went out.
    Delivered,
    /// Another worker holds or completed the claim.
    AlreadyClaimed,
    /// The firing no longer exists as swept — the event moved, was
    /// cancelled, or its account went away.
    Gone,
    /// The owner declined the occurrence, so nothing alerts.
    SkippedDeclined,
}

/// Kind of idempotent historical work triggered by a Google grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarBackfillKind {
    /// Fetch calendars and canonical provider events.
    GoogleCalendar,
}

impl CalendarBackfillKind {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GoogleCalendar => "google_calendar",
        }
    }
}

/// Backfill work created by a grant update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarBackfillJob {
    /// Job identifier.
    pub id: Uuid,
    /// Connected email link.
    pub email_link_id: Uuid,
    /// Calendar account, when already provisioned.
    pub account_id: Option<Uuid>,
    /// Work type.
    pub kind: CalendarBackfillKind,
    /// Grant version this work covers.
    pub grant_version: i64,
}

/// Stable identity of one calendar backfill queue job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarBackfillJobKey {
    /// Durable calendar job identifier.
    pub job_id: Uuid,
    /// Connected inbox the job belongs to.
    pub email_link_id: Uuid,
}

/// Result of trying to fence a Google Calendar backfill delivery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarBackfillClaim {
    /// This delivery owns the returned fencing token.
    Claimed {
        /// Token required by every subsequent lifecycle transition.
        lease_token: Uuid,
        /// Calendar account provisioned by the grant transaction.
        account_id: Uuid,
        /// When the first delivery of this round claimed the job. A round
        /// deferred at Macro's per-inbox request limit keeps it, so a later
        /// delivery skips the calendars the round already synced.
        round_started_at: DateTime<Utc>,
        /// Work saved by earlier deliveries of this round.
        cursor: GoogleBackfillCursor,
    },
    /// The durable job already completed.
    Complete,
    /// Another delivery currently owns the lease.
    Busy,
    /// This delivery belongs to a failed job and must be acknowledged.
    Failed,
    /// No matching Google Calendar job exists.
    NotFound,
}

/// Durable action to take after Google provider or persistence failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarBackfillFailureDisposition {
    /// Release the lease and allow queue retry.
    Retry,
    /// Pause a stalled round until the scheduler can resume it.
    RequestLimitExceeded {
        /// Earliest retry, with a longer cooldown after a failed recovery.
        retry_at: DateTime<Utc>,
    },
    /// The inbox was already marked for reconnect before this delivery.
    InboxNeedsReauth,
    /// Finish the job as a permanent provider failure.
    Permanent,
    /// Finish the job and mark the entire connected inbox for reauthorization.
    ReauthRequired,
    /// Finish the job because the calendar capability, but not necessarily the
    /// Gmail grant, needs incremental consent.
    CalendarPermissionRequired,
}

/// Durable effects applied while failing a Google Calendar backfill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarBackfillFailureOutcome {
    /// Whether an active calendar job transitioned to its requested failure state.
    pub job_transitioned: bool,
    /// Whether the associated inbox newly transitioned to require reauthorization.
    pub link_reauth_transitioned: bool,
}

/// Result of applying an OAuth grant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedGoogleGrant {
    /// Monotonic version of the stored grant.
    pub grant_version: i64,
    /// Whether the durable set of scopes changed.
    pub changed: bool,
    /// Newly scheduled idempotent work.
    pub jobs: Vec<CalendarBackfillJob>,
    /// Whether this grant transition turned off a previously enabled calendar
    /// projection and purged its local `calendar_events` rows.
    pub calendar_disabled: bool,
}

/// A calendar in a provider account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderCalendar {
    /// Provider calendar identifier.
    pub provider_calendar_id: String,
    /// Display name.
    pub name: String,
    /// Description.
    pub description: Option<String>,
    /// IANA timezone.
    pub time_zone: Option<String>,
    /// Provider color.
    pub color: Option<String>,
    /// Provider access role.
    pub access_role: Option<String>,
    /// Whether this is the account's primary calendar.
    pub is_primary: bool,
    /// Whether Macro should display/sync it by default.
    pub is_selected: bool,
    /// Default reminders applied to events that keep `useDefault`.
    pub default_reminders: Vec<EventReminderOverride>,
}

/// Stable organizer-scoped identifier for a retryable event creation.
/// Hex UUIDs satisfy the Google Calendar base32hex event-ID alphabet.
pub fn creation_provider_id(key: Uuid, owner: &str) -> String {
    Uuid::new_v5(&key, owner.as_bytes()).simple().to_string()
}
