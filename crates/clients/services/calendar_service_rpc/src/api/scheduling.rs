//! Scheduling administration domain types mirrored at the RPC boundary.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use uuid::Uuid;

/// A wall-clock window in an availability schedule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeWindow {
    /// Inclusive `HH:MM` start.
    pub start: String,
    /// Exclusive `HH:MM` end.
    pub end: String,
}

/// Availability for one weekday.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeeklyDay {
    /// Sunday is zero.
    pub day: u8,
    /// Non-overlapping local windows.
    pub windows: Vec<TimeWindow>,
}

/// Replacement availability for one local date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateOverride {
    /// Local date in the schedule time zone.
    pub date: NaiveDate,
    /// Empty means unavailable all day.
    pub windows: Vec<TimeWindow>,
}

/// Reusable availability hours interpreted in an IANA time zone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    /// Stable schedule identifier.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// IANA time zone.
    pub time_zone: Tz,
    /// Weekly windows.
    pub weekly: Vec<WeeklyDay>,
    /// Date-specific replacements.
    pub overrides: Vec<DateOverride>,
}

/// Team host assignment policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchedulingMode {
    /// One personal host.
    Individual,
    /// Every selected host must be available.
    Collective,
    /// Assign one available host, balancing booking counts.
    RoundRobin,
}

/// A question on the booking form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// Stable question identifier.
    pub id: Uuid,
    /// Public question label.
    pub label: String,
    /// Whether an answer is mandatory.
    pub required: bool,
}

/// A reusable booking link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookingEventType {
    /// Stable identity.
    pub id: Uuid,
    /// Public title.
    pub title: String,
    /// Unique link segment within a profile.
    pub slug: String,
    /// Public description.
    pub description: String,
    /// Meeting duration in minutes.
    pub duration_minutes: u16,
    /// Meeting location.
    pub location: String,
    /// Generate a Macro call when booked.
    pub macro_call: bool,
    /// Generate a Google Meet conference when booked.
    pub google_meet: bool,
    /// Connected inbox taking this link's bookings, when pinned.
    pub email_link_id: Option<Uuid>,
    /// Whether new bookings are accepted.
    pub enabled: bool,
    /// Referenced availability schedule.
    pub schedule_id: Uuid,
    /// Host assignment policy.
    pub mode: SchedulingMode,
    /// Selected Macro user identities as hosts.
    pub hosts: Vec<String>,
    /// Buffer before a meeting in minutes.
    pub before_minutes: u16,
    /// Buffer after a meeting in minutes.
    pub after_minutes: u16,
    /// Minimum notice in minutes.
    pub notice_minutes: u16,
    /// Maximum days ahead.
    pub horizon_days: u16,
    /// Spacing of offered start times in minutes.
    pub interval_minutes: u16,
    /// Maximum bookings per schedule-local day.
    pub daily_limit: Option<u16>,
    /// Hold bookings for host approval.
    pub requires_confirmation: bool,
    /// Additional booking form questions.
    pub questions: Vec<Question>,
}

/// Editable scheduling configuration for a person or team.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// Opaque profile identifier.
    pub id: Uuid,
    /// Public display name.
    pub name: String,
    /// Public introduction.
    pub description: String,
    /// Reusable schedules.
    pub schedules: Vec<Schedule>,
    /// Personal default schedule for team events.
    pub default_schedule_id: Option<Uuid>,
    /// Booking links.
    pub event_types: Vec<BookingEventType>,
    /// Optimistic concurrency revision.
    pub revision: i64,
}

/// Booking lifecycle state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookingStatus {
    /// Reserved, awaiting host confirmation.
    Pending,
    /// Calendar accepted the event.
    Confirmed,
    /// Cancellation completed.
    Cancelled,
    /// Reserved while a calendar operation is in flight.
    Processing,
    /// Calendar write failed; retained for reconciliation.
    Failed,
}

/// Attendance outcome recorded for a booking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookingAttendance {
    /// Attendance not recorded.
    Unknown,
    /// Meeting took place as expected.
    Attended,
    /// Guest did not attend.
    GuestNoShow,
    /// Required host did not attend.
    HostNoShow,
}

/// Persisted booking visible to authorized profile members.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Booking {
    /// Booking identifier.
    pub id: Uuid,
    /// Booking link identifier.
    pub event_type_id: Uuid,
    /// Snapshot of meeting title.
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
    pub time_zone: Tz,
    /// Assigned hosts.
    pub hosts: Vec<String>,
    /// Lifecycle state.
    pub status: BookingStatus,
    /// Attendance outcome.
    pub attendance: BookingAttendance,
    /// Completed move count.
    pub reschedule_count: u16,
    /// Most recent successful reschedule timestamp.
    pub rescheduled_at: Option<DateTime<Utc>>,
    /// Timestamp when recovery abandoned retries.
    pub abandoned_at: Option<DateTime<Utc>>,
    /// Final location or conference URL.
    pub location: String,
    /// Answers keyed by question id.
    pub answers: BTreeMap<Uuid, String>,
    /// Original labels keyed by question id.
    pub question_labels: BTreeMap<Uuid, String>,
}

/// An available replacement start slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// Absolute start.
    pub starts_at: DateTime<Utc>,
    /// Absolute end.
    pub ends_at: DateTime<Utc>,
}

/// Inclusive local dates and optional booking/host filters for insights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InsightQuery {
    /// First local date, inclusive.
    pub from: NaiveDate,
    /// Last local date, inclusive.
    pub to: NaiveDate,
    /// IANA time zone for dates and hour-of-day grouping.
    pub time_zone: Tz,
    /// Optional booking link filter.
    pub event_type_id: Option<Uuid>,
    /// Optional assigned host filter.
    pub host_id: Option<String>,
}

/// Booking counts for a summary or local day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InsightCounts {
    /// All bookings except failed and processing.
    pub total: u32,
    /// Confirmed, ended bookings excluding no-shows.
    pub completed: u32,
    /// Bookings with at least one completed reschedule.
    pub rescheduled: u32,
    /// Cancelled bookings.
    pub cancelled: u32,
    /// Explicit guest no-shows.
    pub guest_no_show: u32,
    /// Explicit host no-shows.
    pub host_no_show: u32,
}

/// One complete period of booking metrics and chart data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InsightPeriod {
    /// Summary event counts.
    pub counts: InsightCounts,
    /// Scheduled minutes of completed meetings.
    pub meeting_minutes: f64,
    /// Average scheduled duration of confirmed bookings.
    pub average_minutes: f64,
    /// Local-date counts.
    pub days: BTreeMap<NaiveDate, InsightCounts>,
    /// Booking counts by local hour (0..24).
    pub hours: Vec<u32>,
    /// Booking counts by booking link id.
    pub event_counts: BTreeMap<Uuid, u32>,
    /// Booking counts by host id.
    pub host_counts: BTreeMap<String, u32>,
}

/// Current and preceding comparison period booking insights.
#[derive(Clone, Debug, PartialEq)]
pub struct BookingInsights {
    /// Evaluation instant.
    pub as_of: DateTime<Utc>,
    /// Preceding period's first local date.
    pub previous_from: NaiveDate,
    /// Preceding period's last local date.
    pub previous_to: NaiveDate,
    /// Requested period.
    pub current: InsightPeriod,
    /// Preceding comparison period.
    pub previous: InsightPeriod,
}

/// A host's requested lifecycle change to a booking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookingChange {
    /// Approve a pending booking.
    Approve,
    /// Cancel a booking.
    Cancel,
    /// Record or clear attendance.
    Attendance {
        /// Recorded outcome.
        attendance: BookingAttendance,
    },
    /// Move the booking to a new start instant.
    Reschedule {
        /// Replacement start instant.
        starts_at: DateTime<Utc>,
    },
}
