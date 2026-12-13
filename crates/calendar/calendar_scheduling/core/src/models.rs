//! Scheduling value objects and persisted booking records.
use chrono::{DateTime, NaiveDate, Utc};
use model_user::Language;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

/// A wall-clock window in an availability schedule.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(as = BookingTimeWindow))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimeWindow {
    /// Inclusive HH:MM start.
    pub start: String,
    /// Exclusive HH:MM end.
    pub end: String,
}
/// Availability for one weekday.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(as = BookingWeeklyDay))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WeeklyDay {
    /// Sunday is zero.
    pub day: u8,
    /// Non-overlapping local windows.
    pub windows: Vec<TimeWindow>,
}
/// Replacement availability for one date.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(as = BookingDateOverride))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DateOverride {
    /// Local date in the schedule zone.
    pub date: NaiveDate,
    /// Empty means unavailable all day.
    pub windows: Vec<TimeWindow>,
}
/// Reusable hours, with DST interpreted in an IANA zone.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(as = BookingSchedule))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    /// Stable schedule identity.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// IANA time zone.
    #[cfg_attr(feature = "ai_tools", schemars(with = "String"))]
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub time_zone: chrono_tz::Tz,
    /// Weekly windows.
    pub weekly: Vec<WeeklyDay>,
    /// Date-specific replacements.
    pub overrides: Vec<DateOverride>,
}
/// Team host assignment policy.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SchedulingMode {
    /// One personal host.
    Individual,
    /// Every selected host must be available.
    Collective,
    /// Assign one available host, balancing booking counts.
    RoundRobin,
}
/// A question on the booking form.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(as = BookingQuestion))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Question {
    /// Stable identity.
    pub id: Uuid,
    /// Public question label.
    pub label: String,
    /// Whether an answer is mandatory.
    pub required: bool,
}
/// A reusable booking link.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(as = BookingEventType))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EventType {
    /// Stable identity.
    pub id: Uuid,
    /// Public title.
    pub title: String,
    /// Unique link segment within a profile.
    pub slug: String,
    /// Public description.
    pub description: String,
    /// Meeting duration.
    pub duration_minutes: u16,
    /// Meeting location.
    pub location: String,
    /// Generate a Macro call and attach its join link when someone books.
    /// Mutually exclusive with Google Meet. Omitted on links saved before
    /// Macro calls were a booking option, which keep their previous conference.
    #[serde(default)]
    pub macro_call: bool,
    /// Generate a Google Meet conference. Mutually exclusive with a Macro call.
    pub google_meet: bool,
    /// Connected inbox whose primary calendar takes this link's bookings, so
    /// the event lands there and its invitation comes from that address.
    /// Absent books on the host's primary inbox. Personal links only: team
    /// links book on each host's primary inbox.
    #[serde(default)]
    pub email_link_id: Option<Uuid>,
    /// Whether new bookings are accepted.
    pub enabled: bool,
    /// Referenced availability schedule.
    pub schedule_id: Uuid,
    /// Host assignment policy.
    pub mode: SchedulingMode,
    /// Current Macro user identities selected as hosts.
    pub hosts: Vec<String>,
    /// Protected time before a meeting.
    pub before_minutes: u16,
    /// Protected time after a meeting.
    pub after_minutes: u16,
    /// Minimum notice in minutes.
    pub notice_minutes: u16,
    /// Maximum days ahead.
    pub horizon_days: u16,
    /// Spacing of offered start times.
    pub interval_minutes: u16,
    /// Maximum bookings for this event on one schedule-local day.
    pub daily_limit: Option<u16>,
    /// Hold bookings for host approval.
    pub requires_confirmation: bool,
    /// Additional form fields.
    pub questions: Vec<Question>,
}
/// Editable configuration for a person or team.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(as = BookingProfile))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Public, opaque profile identity.
    pub id: Uuid,
    /// Display name on the public page.
    pub name: String,
    /// Public introduction.
    pub description: String,
    /// Reusable schedules.
    pub schedules: Vec<Schedule>,
    /// Personal hours used by team events; absent legacy profiles use their first schedule.
    #[serde(default)]
    pub default_schedule_id: Option<Uuid>,
    /// Booking links.
    pub event_types: Vec<EventType>,
    /// Optimistic concurrency version.
    pub revision: i64,
}
/// A profile's private ownership boundary.
#[derive(Clone, Debug)]
pub struct OwnedProfile {
    /// Owning Macro user, absent for team profiles.
    pub user_id: Option<String>,
    /// Owning Macro team, absent for personal profiles.
    pub team_id: Option<Uuid>,
    /// Editable/public configuration.
    pub profile: Profile,
}
/// Booking lifecycle state.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BookingStatus {
    /// Reserved, awaiting host confirmation.
    Pending,
    /// Provider calendar has accepted the event.
    Confirmed,
    /// Cancellation completed.
    Cancelled,
    /// Reserved while a calendar operation is in flight.
    Processing,
    /// Calendar write failed; reservation retained for safe reconciliation.
    Failed,
}
/// Attendance recorded by an assigned host or profile administrator after a meeting.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BookingAttendance {
    /// Attendance has not been recorded; elapsed time does not imply attendance.
    #[default]
    Unknown,
    /// The meeting took place with the expected participants.
    Attended,
    /// The guest did not attend.
    GuestNoShow,
    /// A required host did not attend.
    HostNoShow,
}
/// Public booking details, also visible to authorized profile members.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Booking {
    /// Booking identity.
    pub id: Uuid,
    /// Booking link identity.
    pub event_type_id: Uuid,
    /// Snapshot of the meeting title.
    pub title: String,
    /// Booker's name.
    pub name: String,
    /// Booker's email.
    pub email: String,
    /// Absolute meeting start.
    pub starts_at: DateTime<Utc>,
    /// Absolute meeting end.
    pub ends_at: DateTime<Utc>,
    /// Booker's display time zone.
    #[cfg_attr(feature = "ai_tools", schemars(with = "String"))]
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub time_zone: chrono_tz::Tz,
    /// Assigned hosts. Empty in responses to the booker, since a Macro user
    /// identity carries the host's sign-in address.
    pub hosts: Vec<String>,
    /// Current lifecycle state.
    pub status: BookingStatus,
    /// Explicit attendance outcome; existing booking records default to unknown.
    #[serde(default)]
    pub attendance: BookingAttendance,
    /// Number of successfully completed moves to a different start time.
    #[serde(default)]
    pub reschedule_count: u16,
    /// When the most recent successful reschedule completed.
    #[serde(default)]
    pub rescheduled_at: Option<DateTime<Utc>>,
    /// When Macro stopped trying to update the host's calendar for the
    /// booking's latest change. A failed booking with this set is not being
    /// retried, and cancelling it is the way to release its time.
    #[serde(default)]
    pub abandoned_at: Option<DateTime<Utc>>,
    /// Final location or conference URL.
    pub location: String,
    /// Answers keyed by question identity.
    pub answers: BTreeMap<Uuid, String>,
    /// Original labels for answers, independent of later event-type edits.
    #[serde(default)]
    pub question_labels: BTreeMap<Uuid, String>,
}
/// Private persisted state, never returned from a public profile endpoint.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookingRecord {
    /// Monotonic version fencing every mutation, including same-status edits.
    #[serde(default)]
    pub revision: u32,
    /// Event rules captured at booking time, so deleting a link cannot orphan bookings.
    pub event: EventType,
    /// Availability schedule captured when the booking was made.
    pub schedule: Schedule,
    /// Booking details.
    pub booking: Booking,
    /// Owning profile.
    pub profile_id: Uuid,
    /// Unguessable booker management capability.
    pub token: Uuid,
    /// Client-generated idempotency identity.
    pub request_id: Uuid,
    /// Creation calendar pinned before the first provider attempt.
    #[serde(default)]
    pub calendar_id: Option<Uuid>,
    /// Durable intent and retry fence for an in-flight provider operation.
    #[serde(default)]
    pub operation: Option<CalendarOperation>,
    /// Calendar event produced by the provider.
    pub calendar_event_id: Option<Uuid>,
    /// Earliest occupied instant including buffer.
    pub busy_start: DateTime<Utc>,
    /// Latest occupied instant including buffer.
    pub busy_end: DateTime<Utc>,
    /// Interface language of the page the guest last booked or moved the
    /// booking on, which Macro's line in the calendar event is written in.
    #[serde(default, deserialize_with = "known_language")]
    pub language: Option<Language>,
}
/// A request to reserve an offered slot.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookingRequest {
    /// Selected absolute start.
    pub starts_at: DateTime<Utc>,
    /// Booker name.
    pub name: String,
    /// Booker email.
    pub email: String,
    /// Booker display zone.
    pub time_zone: chrono_tz::Tz,
    /// Question answers.
    pub answers: BTreeMap<Uuid, String>,
    /// Unique retry-safe operation identity.
    pub request_id: Uuid,
    /// Interface language of the booking page.
    #[serde(default, deserialize_with = "known_language")]
    pub language: Option<Language>,
}
/// A language tag this build knows, or `None` for one it doesn't: a page
/// or a stored booking from a newer build must not fail to load.
pub fn known_language<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Language>, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.and_then(|tag| tag.parse().ok()))
}
/// A host's occupied range.
#[derive(Clone, Debug)]
pub struct BusyRange {
    /// Host identity.
    pub host: String,
    /// Inclusive instant.
    pub start: DateTime<Utc>,
    /// Exclusive instant.
    pub end: DateTime<Utc>,
}
/// Available slot and the hosts who can satisfy it.
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(as = BookingSlot))]
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// Absolute start.
    pub starts_at: DateTime<Utc>,
    /// Absolute end.
    pub ends_at: DateTime<Utc>,
    /// Host candidates, retained only on the server.
    #[serde(skip)]
    pub hosts: Vec<String>,
}
/// The visitor's dates in a requested range that have at least one start time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableDays {
    /// Dates with a start time, in the visitor's zone, earliest first.
    pub days: Vec<NaiveDate>,
    /// The last date, in the visitor's zone, the link's booking horizon
    /// reaches: no later date has times.
    pub bookable_through: NaiveDate,
}
/// Membership facts from the owning teams domain.
#[derive(Clone, Debug)]
pub struct TeamMember {
    /// Macro user identity.
    pub user_id: String,
    /// Whether this member is a team owner or admin, who may manage any host's bookings.
    pub admin: bool,
}
/// A failed settings rule. Its stable name is safe to record without the input.
#[derive(Debug, thiserror::Error, strum::AsRefStr)]
#[strum(serialize_all = "camelCase")]
pub enum SettingsRule {
    /// Display name exceeds the page limit.
    #[error("Use at most 200 characters for the display name.")]
    PageName,
    /// Introduction exceeds the page limit.
    #[error("Use at most 4000 characters for the introduction.")]
    PageDescription,
    /// Too many schedules on the page.
    #[error("Use at most 30 availability schedules.")]
    ScheduleCount,
    /// Too many links on the page.
    #[error("Use at most 100 booking links.")]
    LinkCount,
    /// Missing or oversized schedule name.
    #[error("Give the schedule a name of at most 100 characters.")]
    ScheduleName,
    /// Duplicate schedule identity or invalid schedule size.
    #[error("Invalid availability schedule")]
    Schedule,
    /// Duplicate or out-of-range weekday.
    #[error("Each weekday must appear exactly once")]
    Weekdays,
    /// Multiple overrides on the same date.
    #[error("Only one override is allowed per date")]
    Overrides,
    /// Missing default schedule.
    #[error("Choose an existing default availability schedule")]
    DefaultSchedule,
    /// Invalid or duplicate link identity.
    #[error("Booking links must have unique lowercase slugs")]
    Slug,
    /// Missing or oversized link title.
    #[error("Give the booking link a title of at most 200 characters.")]
    Title,
    /// Link description exceeds the limit.
    #[error("Use at most 4000 characters for the description.")]
    Description,
    /// Meeting location or joining instructions exceed the limit.
    #[error("Use at most 2000 characters for the location.")]
    Location,
    /// Meeting duration is outside the supported range.
    #[error("Duration must be between 5 and 480 minutes.")]
    DurationMinutes,
    /// Slot spacing is outside the supported range.
    #[error("Time-slot interval must be between 5 and 480 minutes.")]
    IntervalMinutes,
    /// Booking horizon is outside the supported range.
    #[error("Booking window must be between 1 and 365 days.")]
    HorizonDays,
    /// Buffer before a meeting exceeds the limit.
    #[error("Use at most 7 days before a meeting.")]
    BeforeMinutes,
    /// Buffer after a meeting exceeds the limit.
    #[error("Use at most 7 days after a meeting.")]
    AfterMinutes,
    /// Minimum advance notice exceeds the limit.
    #[error("Use at most 7 days of minimum notice.")]
    NoticeMinutes,
    /// Daily booking cap is outside the supported range.
    #[error("Daily limit must be between 1 and 100 bookings.")]
    DailyLimit,
    /// Link references a missing schedule.
    #[error("Choose an existing availability schedule.")]
    ScheduleId,
    /// Empty, duplicate or oversized host selection.
    #[error("Choose between 1 and 30 distinct hosts.")]
    Hosts,
    /// Link mode is incompatible with the owner.
    #[error("Scheduling type does not match the profile")]
    Mode,
    /// Multiple conferencing providers selected.
    #[error("Choose either a Macro call or Google Meet")]
    MeetingType,
    /// Team link pins a personal account.
    #[error("Team booking links book on each host's primary account")]
    TeamAccount,
    /// Invalid question count, identities or labels.
    #[error("Use up to 20 distinct questions with labels of 1 to 500 characters.")]
    Questions,
    /// Wall time is not five characters long.
    #[error("Times must use HH:MM")]
    TimeFormat,
    /// Wall time cannot be parsed.
    #[error("Invalid time")]
    Time,
    /// Too many intervals in a day.
    #[error("At most eight time ranges are allowed per day")]
    WindowCount,
    /// Empty, reversed or overlapping time ranges.
    #[error("Time ranges must be positive and cannot overlap")]
    Overlap,
    /// Personal page creation requires a writable primary calendar.
    #[error("Connect a calendar to create a booking link")]
    BookingCalendar,
    /// Selected inbox is no longer bookable.
    #[error("Choose one of your connected accounts for this booking link")]
    EmailLinkId,
    /// Selected inbox cannot add a video conference.
    #[error("This account can't add video meetings. Choose a Macro call or a custom location.")]
    VideoMeetings,
    /// New manual approvals are unsupported.
    #[error("Manual approval is not available yet. Use automatic confirmation.")]
    Confirmation,
    /// Host does not belong to the page owner.
    #[error("Every host must be a current member of this calendar's owner")]
    HostMembership,
}

/// Use-case failures mapped by transport adapters.
#[derive(Debug, thiserror::Error, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Error {
    /// Invalid configuration or request.
    #[error("{0}")]
    Invalid(String),
    /// A rejected booking setting with a machine-readable rule.
    #[error(transparent)]
    InvalidSetting(#[from] SettingsRule),
    /// Missing profile, link, or booking.
    #[error("Scheduling resource not found")]
    NotFound,
    /// Caller lacks membership or editing rights.
    #[error("You do not have permission to manage this calendar")]
    Forbidden,
    /// Stale revision or slot no longer available.
    #[error("This time or configuration has changed. Refresh and try again.")]
    Conflict,
    /// A host's calendar is not available for reliable conflict checking.
    #[error("A host's calendar is unavailable or still syncing. Please try again later.")]
    CalendarUnavailable,
    /// A host's calendar refused the change for good, such as a host with no
    /// writable calendar; retrying the same change cannot succeed.
    #[error("A host's calendar cannot take this booking.")]
    CalendarRejected,
    /// Public scheduling budget is exhausted for this profile.
    #[error("Too many scheduling requests. Please try again later.")]
    RateLimited,
    /// Persistence or provider operation failed.
    #[error("Scheduling is temporarily unavailable")]
    Unavailable,
}

/// Published booking-page fields, excluding internal hosts and scheduling configuration.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicProfile {
    /// Opaque page identity.
    pub id: Uuid,
    /// Public owner name.
    pub name: String,
    /// Public introduction.
    pub description: String,
    /// Only currently enabled booking links.
    pub event_types: Vec<PublicEvent>,
}
/// Public presentation of a bookable event.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicEvent {
    /// Event identity.
    pub id: Uuid,
    /// Public title.
    pub title: String,
    /// Link path segment.
    pub slug: String,
    /// Public description.
    pub description: String,
    /// Meeting length.
    pub duration_minutes: u16,
    /// Location shared by the host.
    pub location: String,
    /// Whether a Macro call will be created for the booking.
    pub macro_call: bool,
    /// Whether a Google Meet will be created.
    pub google_meet: bool,
    /// Information requested from the booker.
    pub questions: Vec<Question>,
    /// Whether the host must approve.
    pub requires_confirmation: bool,
    /// Individual or team scheduling behavior.
    pub mode: SchedulingMode,
}

/// Durable provider intent. A recovery worker resumes the same operation after a crash.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarOperation {
    /// Stable identity fencing completion against newer operations.
    pub id: Uuid,
    /// Number of recovery claims; also fences an expired worker.
    pub attempt: u32,
    /// Earliest time another worker may claim this operation.
    pub retry_at: DateTime<Utc>,
    /// Intended provider change, retained through failures.
    pub kind: CalendarOperationKind,
    /// When recovery stopped retrying: the calendar refused the change, or the
    /// meeting started while it kept failing. The booking stays failed and is
    /// never claimed again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abandoned_at: Option<DateTime<Utc>>,
    /// The calendar refused the first attempt, so nothing reached it: an
    /// abandoned create left no event behind.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsent: bool,
}
/// Provider changes that can be retried without creating a second event.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CalendarOperationKind {
    /// Create one event using the booking identity as the idempotency key.
    Create,
    /// Move the existing event and restore this terminal booking status.
    Move {
        /// Status before the move.
        status: BookingStatus,
        /// Original start, used to count successful changes exactly once.
        original_start: DateTime<Utc>,
    },
    /// Cancel the provider event before releasing its host reservations.
    Cancel,
}

/// Shared public API budgets, independent of application replica count.
#[derive(Clone, Copy)]
pub enum PublicBudget {
    /// Availability calculations: 120 per minute per profile.
    Availability,
    /// New reservations: 30 per hour per profile.
    Booking,
}
