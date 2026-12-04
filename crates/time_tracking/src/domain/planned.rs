//! Planned sessions: a person's plan to work on a task from one instant to
//! another, and the rules plans follow. A plan is never logged time. It is
//! stored apart from entries, so no Time logged, summary, export or event
//! counts it, and it never touches the task's Start or Due.

#[cfg(test)]
mod test;

use chrono::{DateTime, DurationRound, NaiveDate, NaiveTime, TimeDelta, Utc};
use chrono_tz::Tz;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::models::{
    EntrySpan, EntryValues, LATEST_ENTRY_MONTHS_AHEAD, MAX_ENTRY_MINUTES, NewEntryRow, TimeEntry,
    TimeEntrySource, TimeTrackingError, earliest_entry_date,
};

/// The longest session: as long as the longest entry, 24 hours.
pub const MAX_SESSION_MINUTES: u16 = MAX_ENTRY_MINUTES;

/// The shortest session: as short as the shortest entry, one minute. The
/// calendar snaps to half hours and the keyboard takes "15m", both above it.
pub const MIN_SESSION_MINUTES: u16 = 1;

/// The longest span sessions or entries are listed over: a month view's six
/// weeks, with room for the days a time zone shifts them.
pub const MAX_RANGE_DAYS: i64 = 62;

/// The most sessions one span lists.
pub const MAX_RANGE_SESSIONS: u16 = 500;

/// The most entries one run of days lists.
pub const MAX_RANGE_ENTRIES: u16 = 1000;

/// What [`TimeTrackingError::NotFound`] names for a session that is gone or
/// is not the caller's.
pub const MISSING_SESSION: &str = "planned session";

/// Sessions are kept to the minute, so their length is whole minutes.
fn to_minute(instant: DateTime<Utc>) -> Result<DateTime<Utc>, TimeTrackingError> {
    instant
        .duration_trunc(TimeDelta::minutes(1))
        .map_err(|_| TimeTrackingError::InvalidInput("that time is out of range".to_string()))
}

/// Only the person who planned a session may see, move, remove or log it.
pub fn may_change_session(session: &PlannedSession, caller: &MacroUserIdStr<'_>) -> bool {
    session.user_id.as_ref() == caller.as_ref()
}

/// A person's plan to work on a task over a span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlannedSession {
    /// The session's id; the entry it becomes when logged keeps it.
    pub id: Uuid,
    /// The task document the work is planned on.
    pub task_id: String,
    /// The person who planned it, the only one who sees it.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub user_id: MacroUserIdStr<'static>,
    /// When the work is planned to start, to the minute.
    pub starts_at: DateTime<Utc>,
    /// When it is planned to end, after the start, at most 24 hours later.
    pub ends_at: DateTime<Utc>,
    /// Length in whole minutes.
    pub minutes: u16,
    /// When it was planned.
    pub created_at: DateTime<Utc>,
    /// When it last moved.
    pub updated_at: DateTime<Utc>,
}

/// A planned session a stopped timer's entry replaced, as it stood: what
/// Undo on that switch sends back to plan it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReplacedSession {
    /// The session's id.
    pub id: Uuid,
    /// When it was planned to start.
    pub starts_at: DateTime<Utc>,
    /// When it was planned to end.
    pub ends_at: DateTime<Utc>,
}

/// When a session starts and ends, validated against the session rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionSpan {
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
}

impl SessionSpan {
    /// Keep both ends to the minute and check the session rules: one minute to
    /// 24 hours long, starting from 2000 to a year past `now`.
    pub fn new(
        starts_at: DateTime<Utc>,
        ends_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<Self, TimeTrackingError> {
        let starts_at = to_minute(starts_at)?;
        let ends_at = to_minute(ends_at)?;
        let minutes = (ends_at - starts_at).num_minutes();
        if minutes < i64::from(MIN_SESSION_MINUTES) || minutes > i64::from(MAX_SESSION_MINUTES) {
            return Err(TimeTrackingError::InvalidInput(format!(
                "a planned session is between {MIN_SESSION_MINUTES} minute and {} hours, and ends after it starts",
                MAX_SESSION_MINUTES / 60
            )));
        }
        let earliest = earliest_entry_date().and_time(NaiveTime::MIN).and_utc();
        let latest = now
            .checked_add_months(LATEST_ENTRY_MONTHS_AHEAD)
            .unwrap_or(DateTime::<Utc>::MAX_UTC);
        if starts_at < earliest || starts_at > latest {
            return Err(TimeTrackingError::InvalidInput(format!(
                "a planned session starts from {} to a year from now",
                earliest_entry_date()
            )));
        }
        Ok(Self { starts_at, ends_at })
    }

    /// When the session starts.
    pub fn starts_at(&self) -> DateTime<Utc> {
        self.starts_at
    }

    /// When it ends.
    pub fn ends_at(&self) -> DateTime<Utc> {
        self.ends_at
    }

    /// Its length in whole minutes.
    pub fn minutes(&self) -> u16 {
        u16::try_from((self.ends_at - self.starts_at).num_minutes()).unwrap_or(MAX_SESSION_MINUTES)
    }
}

/// A session a person plans on a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPlannedSession {
    /// Client-chosen id, so a retried request plans once.
    pub id: Option<Uuid>,
    /// When the work is to start.
    pub starts_at: DateTime<Utc>,
    /// When it is to end.
    pub ends_at: DateTime<Utc>,
}

/// A session ready to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSessionRow {
    /// The session's id.
    pub id: Uuid,
    /// The task document.
    pub task_id: String,
    /// Who planned it.
    pub user_id: MacroUserIdStr<'static>,
    /// When it starts and ends.
    pub span: SessionSpan,
}

/// Where a page of a task's sessions continues: after this start and id,
/// earliest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlannedSessionCursor {
    /// The start of the last session returned.
    pub starts_at: DateTime<Utc>,
    /// The id of the last session returned.
    pub id: Uuid,
}

/// Which page of the caller's sessions on a task to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlannedSessionPageRequest {
    /// Sessions per page; [`crate::domain::models::DEFAULT_PAGE_LIMIT`] when absent.
    pub limit: Option<u8>,
    /// Continue after this session.
    pub after: Option<PlannedSessionCursor>,
    /// Only sessions ending after this instant: under way or still to come.
    pub from: Option<DateTime<Utc>>,
}

/// The caller's sessions on a task, earliest start first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlannedSessionPage {
    /// Sessions of this page.
    pub sessions: Vec<PlannedSession>,
    /// Where the next page starts; absent on the last page.
    pub next_cursor: Option<PlannedSessionCursor>,
}

/// A span of instants, `[from, to)`, at most [`MAX_RANGE_DAYS`] long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionRange {
    from: DateTime<Utc>,
    to: DateTime<Utc>,
}

impl SessionRange {
    /// Check that `to` is after `from` and the span is short enough.
    pub fn new(from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Self, TimeTrackingError> {
        if to <= from || to - from > TimeDelta::days(MAX_RANGE_DAYS) {
            return Err(TimeTrackingError::InvalidInput(format!(
                "the span ends after it starts and is at most {MAX_RANGE_DAYS} days"
            )));
        }
        Ok(Self { from, to })
    }

    /// Its first instant.
    pub fn from(&self) -> DateTime<Utc> {
        self.from
    }

    /// The instant after its last.
    pub fn to(&self) -> DateTime<Utc> {
        self.to
    }

    /// The earliest start a session overlapping the span can have.
    pub fn earliest_start(&self) -> DateTime<Utc> {
        earliest_start_ending_after(self.from)
    }
}

/// The earliest start a session ending after `instant` can have: one longest
/// session before it.
pub fn earliest_start_ending_after(instant: DateTime<Utc>) -> DateTime<Utc> {
    instant - TimeDelta::minutes(i64::from(MAX_SESSION_MINUTES))
}

/// The caller's sessions overlapping a span, earliest start first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlannedSessions {
    /// The sessions, on tasks the caller can see, out of the Trash.
    pub sessions: Vec<PlannedSession>,
    /// False when more than [`MAX_RANGE_SESSIONS`] overlapped the span.
    pub complete: bool,
}

/// Days in a person's own calendar, both included, at most [`MAX_RANGE_DAYS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayRange {
    from: NaiveDate,
    to: NaiveDate,
}

impl DayRange {
    /// Check that `to` is not before `from` and the run is short enough.
    pub fn new(from: NaiveDate, to: NaiveDate) -> Result<Self, TimeTrackingError> {
        if to < from || (to - from).num_days() >= MAX_RANGE_DAYS {
            return Err(TimeTrackingError::InvalidInput(format!(
                "the days run forward and are at most {MAX_RANGE_DAYS}"
            )));
        }
        Ok(Self { from, to })
    }

    /// The first day.
    pub fn from(&self) -> NaiveDate {
        self.from
    }

    /// The last day.
    pub fn to(&self) -> NaiveDate {
        self.to
    }
}

/// The caller's own entries over a run of days, oldest day first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct LoggedEntries {
    /// The entries, on tasks the caller can see, out of the Trash.
    pub entries: Vec<TimeEntry>,
    /// False when more than [`MAX_RANGE_ENTRIES`] fell in the days.
    pub complete: bool,
}

/// How to log a session.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LogPlannedSession {
    /// The zone whose calendar day the entry takes, from the session's start;
    /// UTC when absent.
    pub time_zone: Option<Tz>,
    /// What the time was spent on.
    pub note: Option<String>,
}

/// The entry a session logs at `now`: its span, its length, and its start's
/// day in `time_zone` (UTC when absent), under the session's id, as a stopped
/// timer's entry is dated and keeps the timer's id. A session that has not
/// started yet cannot be logged.
pub fn session_entry(
    session: &PlannedSession,
    log: &LogPlannedSession,
    now: DateTime<Utc>,
) -> Result<NewEntryRow, TimeTrackingError> {
    if session.starts_at > now {
        return Err(TimeTrackingError::InvalidInput(
            "a planned session can be logged once it has started".to_string(),
        ));
    }
    let date = match log.time_zone {
        Some(zone) => session.starts_at.with_timezone(&zone).date_naive(),
        None => session.starts_at.date_naive(),
    };
    let span = EntrySpan::from_parts(Some(session.starts_at), Some(session.ends_at))?;
    Ok(NewEntryRow {
        id: session.id,
        task_id: session.task_id.clone(),
        user_id: session.user_id.clone(),
        values: EntryValues::validate(
            date,
            session.minutes,
            log.note.clone(),
            span,
            now.date_naive(),
        )?,
        source: TimeEntrySource::Manual,
    })
}
