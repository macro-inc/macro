//! Wakes, the stretches of time they are billed for, and the rules both follow.

#[cfg(test)]
mod test;

use chrono::{DateTime, DurationRound, NaiveDate, TimeDelta, Utc};
use chrono_tz::Tz;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// The header a teammate's runtime names its wake in: the same UUIDv7 the
/// vault takes.
pub const WAKE_HEADER: &str = "x-macro-agent-session-id";

/// The header naming the Macro task a wake works on; a wake without it is a
/// reply.
pub const TASK_HEADER: &str = "x-macro-task";

/// The header naming the owner's IANA zone, whose days a wake's time counts on.
pub const TIME_ZONE_HEADER: &str = "x-macro-time-zone";

/// A wake with no model call for this long, and no finish, has ended.
pub const WAKE_IDLE_CLOSE: TimeDelta = TimeDelta::minutes(15);

/// Pieces shorter than this are not billed: a reply that outlasts a job by a
/// few seconds would otherwise bill a whole minute.
pub const MIN_SEGMENT: TimeDelta = TimeDelta::seconds(30);

/// The longest a wake is billed for, however long it stays open.
pub const WAKE_MAX: TimeDelta = TimeDelta::hours(8);

/// How old a wake id may be, by the server's clock.
const WAKE_PAST: TimeDelta = TimeDelta::hours(24);

/// How far ahead of the server's clock a wake id may be.
const WAKE_FUTURE: TimeDelta = TimeDelta::minutes(5);

/// The namespace of ids this crate derives (synthetic wakes, entries).
const NAMESPACE: Uuid = Uuid::from_u128(0x6a1e_51c2_0b7d_4f0e_9a8b_7c3d_2e1f_0a5b);

/// One run of a teammate's brain, named by its runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WakeId(pub Uuid);

impl WakeId {
    /// The wake a header names: a UUIDv7 from the last day, at most five
    /// minutes ahead of `now`. Anything else names no wake.
    pub fn parse(header: &str, now: DateTime<Utc>) -> Option<Self> {
        let id = Uuid::parse_str(header.trim()).ok()?;
        if id.get_version_num() != 7 {
            return None;
        }
        let (seconds, nanos) = id.get_timestamp()?.to_unix();
        let at = DateTime::from_timestamp(i64::try_from(seconds).ok()?, nanos)?;
        (at >= now - WAKE_PAST && at <= now + WAKE_FUTURE).then_some(Self(id))
    }

    /// Where a wake's work goes on after it settled (a tool ran longer than
    /// the idle allowance, or a call streamed past it): a wake of its own per
    /// quarter hour, so the time after is billed too.
    pub fn continuation(self, at: DateTime<Utc>) -> Self {
        let quarter = at.timestamp().div_euclid(15 * 60);
        let name = format!("continued:{}:{quarter}", self.0);
        Self(Uuid::new_v5(&NAMESPACE, name.as_bytes()))
    }

    /// The wake model calls that name none belong to: one per teammate per
    /// clock hour, so no runtime goes unrecorded.
    pub fn unattributed(agent: &MacroUserIdStr<'_>, at: DateTime<Utc>) -> Self {
        let hour = at
            .duration_trunc(TimeDelta::hours(1))
            .unwrap_or(at)
            .timestamp();
        let name = format!("unattributed:{}:{hour}", agent.as_ref());
        Self(Uuid::new_v5(&NAMESPACE, name.as_bytes()))
    }
}

impl std::fmt::Display for WakeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// What one model call tells the ledger about its wake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WakeStamp {
    /// The wake.
    pub wake: WakeId,
    /// The teammate's account.
    pub agent: MacroUserIdStr<'static>,
    /// The teammate's team.
    pub team_id: Uuid,
    /// The task a job works on; none for a reply.
    pub task_id: Option<String>,
    /// The owner's zone, when the runtime said.
    pub time_zone: Option<Tz>,
}

/// A wake as the ledger holds it, by the server's clock only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wake {
    /// The wake.
    pub id: WakeId,
    /// The task a job works on; none for a reply.
    pub task_id: Option<String>,
    /// The owner's zone; UTC when the runtime never said.
    pub time_zone: Option<Tz>,
    /// The first model call.
    pub first_seen_at: DateTime<Utc>,
    /// The end of the latest model call.
    pub last_seen_at: DateTime<Utc>,
    /// When the runtime said the wake finished.
    pub finished_at: Option<DateTime<Utc>>,
}

impl Wake {
    /// Whether the wake works on a task (a job), not a reply.
    pub fn is_job(&self) -> bool {
        self.task_id.is_some()
    }

    /// When the wake ended, once it has: at its finish (never past its last
    /// model call by more than [`WAKE_IDLE_CLOSE`]), or at its last model call
    /// once it has been idle that long. Never more than [`WAKE_MAX`] long.
    pub fn ended_at(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let idle_end = self.last_seen_at + WAKE_IDLE_CLOSE;
        let end = match self.finished_at {
            Some(finished) => finished.min(idle_end).max(self.last_seen_at),
            None if now >= idle_end => self.last_seen_at,
            None => return None,
        };
        Some(end.min(self.first_seen_at + WAKE_MAX))
    }

    /// The day `at` falls on in the wake's zone.
    pub fn day_of(&self, at: DateTime<Utc>) -> NaiveDate {
        match self.time_zone {
            Some(zone) => at.with_timezone(&zone).date_naive(),
            None => at.date_naive(),
        }
    }

    /// The first instant of the day after `at`'s, in the wake's zone: its
    /// midnight, or the first hour that exists in a zone whose clocks skip
    /// midnight. Always after `at`.
    fn next_midnight(&self, at: DateTime<Utc>) -> DateTime<Utc> {
        let next = self.day_of(at).succ_opt().unwrap_or(NaiveDate::MAX);
        let start = match self.time_zone {
            Some(zone) => (0..24)
                .filter_map(|hour| next.and_hms_opt(hour, 0, 0))
                .find_map(|local| local.and_local_timezone(zone).earliest())
                .map(|local| local.with_timezone(&Utc)),
            None => next.and_hms_opt(0, 0, 0).map(|midnight| midnight.and_utc()),
        };
        start
            .filter(|start| *start > at)
            .unwrap_or(at + TimeDelta::days(1))
    }

    /// Cut `stretch` at each of the wake's midnights, so each piece is on one day.
    pub fn split_by_day(&self, stretch: Stretch) -> Vec<Stretch> {
        let mut pieces = Vec::new();
        let mut start = stretch.start;
        while start < stretch.end {
            let end = self
                .next_midnight(start)
                .min(stretch.end)
                .max(start + TimeDelta::seconds(1));
            pieces.push(Stretch { start, end });
            start = end;
        }
        pieces
    }
}

/// A half-open stretch of time, `start` included, `end` not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stretch {
    /// Its first instant.
    pub start: DateTime<Utc>,
    /// The instant after it.
    pub end: DateTime<Utc>,
}

impl Stretch {
    /// The stretch, when it is not empty.
    pub fn new(start: DateTime<Utc>, end: DateTime<Utc>) -> Option<Self> {
        (end > start).then_some(Self { start, end })
    }

    /// Its length.
    pub fn length(&self) -> TimeDelta {
        self.end - self.start
    }

    /// The parts of `self` that none of `taken` covers, in order.
    pub fn minus(&self, taken: &[Stretch]) -> Vec<Stretch> {
        let mut taken: Vec<Stretch> = taken
            .iter()
            .filter(|other| other.start < self.end && other.end > self.start)
            .copied()
            .collect();
        taken.sort();
        let mut free = Vec::new();
        let mut cursor = self.start;
        for other in taken {
            if other.start > cursor {
                free.extend(Self::new(cursor, other.start.min(self.end)));
            }
            cursor = cursor.max(other.end);
            if cursor >= self.end {
                break;
            }
        }
        free.extend(Self::new(cursor, self.end));
        free
    }
}

/// Where a settled stretch's time goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentTask {
    /// The task the job worked on.
    Job(String),
    /// The teammate's standing task: replies with no job running.
    Standing,
}

/// One piece of a wake's time on one day, claimed so no other wake bills it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// The wake it belongs to.
    pub wake: WakeId,
    /// Where its time goes.
    pub task: SegmentTask,
    /// When.
    pub stretch: Stretch,
    /// The day it counts on, in the owner's zone.
    pub date: NaiveDate,
}

impl Segment {
    /// The time entry id the segment is recorded under: the same on every
    /// retry.
    pub fn entry_id(&self) -> Uuid {
        let name = format!(
            "entry:{}:{}",
            self.wake,
            self.stretch.start.timestamp_micros()
        );
        Uuid::new_v5(&NAMESPACE, name.as_bytes())
    }
}

/// A claimed segment whose time entry is not written yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSegment {
    /// The segment.
    pub segment: Segment,
    /// The teammate.
    pub agent: MacroUserIdStr<'static>,
    /// The task it goes on: the job's, or the standing task when it was
    /// registered. `None` while a standing segment has no task to go on.
    pub task_id: Option<String>,
}

/// Errors of the billing domain.
#[derive(Debug, thiserror::Error)]
pub enum BillingError {
    /// The request breaks a rule.
    #[error("{0}")]
    InvalidInput(String),
    /// The wake or task does not exist or is not the caller's.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// The caller may see it but not change it.
    #[error("{0}")]
    Forbidden(&'static str),
    /// Storage or another dependency failed.
    #[error("internal teammate billing error")]
    Internal(rootcause::Report),
}

impl From<rootcause::Report> for BillingError {
    fn from(report: rootcause::Report) -> Self {
        Self::Internal(report)
    }
}
