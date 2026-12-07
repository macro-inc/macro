//! Task dates, the moment each one fires, and the firing handed to handlers.

use chrono::{
    DateTime, Duration, FixedOffset, NaiveTime, Offset as _, SubsecRound, TimeZone, Timelike, Utc,
};
use chrono_tz::Tz;
use model_owner::Owner;
use properties_types::shared::{DateValue, status::StatusCategory};
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// The hour a whole-day date fires on its day, in its owner's time zone. The
/// migration that backfilled `task_date_firings` wrote its wake times for 9:00.
pub const WHOLE_DAY_FIRE_HOUR: u32 = 9;

/// How late a firing may still go out after its moment, as when the sweep was
/// down for a deploy or an outage; one later than this is dropped. Calendar
/// reminders use the same bound.
pub const LATENESS_BOUND: Duration = Duration::minutes(30);

const FIRE_TIME: NaiveTime = match NaiveTime::from_hms_opt(WHOLE_DAY_FIRE_HOUR, 0, 0) {
    Some(time) => time,
    None => panic!("WHOLE_DAY_FIRE_HOUR is an hour of the day"),
};

const SECONDS_PER_DAY: i64 = 24 * 60 * 60;

/// UTC offsets run from -12:00 to +14:00, so one read from a time of day is
/// ambiguous by a day near either end. Offsets from this one up are read as
/// the day before: -10:00 (Hawaii) rather than +14:00 (Kiribati), and +13:00
/// (New Zealand in summer, Tonga) rather than -11:00 (American Samoa).
const FIRST_WESTERN_OFFSET: i64 = 14 * 60 * 60;

/// The westernmost UTC offset in use is -12:00.
const WESTMOST_OFFSET_HOURS: i64 = 12;

/// Every UTC offset in use is a whole number of quarter hours.
const OFFSET_STEP_SECONDS: i64 = 15 * 60;

/// Which of a task's dates a firing is for.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumString, strum::AsRefStr, strum::Display,
)]
#[strum(serialize_all = "snake_case")]
pub enum TaskDateKind {
    /// The Due Date property.
    Due,
    /// The Start Date property.
    Start,
}

impl TaskDateKind {
    /// The system property that holds this date.
    pub const fn property(self) -> Uuid {
        match self {
            Self::Due => SystemPropertyKey::DUE_DATE_UUID,
            Self::Start => SystemPropertyKey::START_DATE_UUID,
        }
    }

    /// The date a property holds, if it is one of a task's dates.
    pub fn of_property(definition_id: Uuid) -> Option<Self> {
        match definition_id {
            SystemPropertyKey::DUE_DATE_UUID => Some(Self::Due),
            SystemPropertyKey::START_DATE_UUID => Some(Self::Start),
            _ => None,
        }
    }
}

/// A task date's value: an instant, and whether its time of day was set. Kept
/// at the database's microsecond precision, so a value read back compares
/// equal to the one written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskDate {
    at: DateTime<Utc>,
    has_time: bool,
}

impl TaskDate {
    /// A date at `at`, with or without its time of day.
    pub fn new(at: DateTime<Utc>, has_time: bool) -> Self {
        Self {
            at: at.trunc_subsecs(6),
            has_time,
        }
    }

    /// Whether two reads are the same value. Within a millisecond: a value
    /// written with finer digits reads back rounded from Postgres (the
    /// backfill's cast) but truncated from an event, and no client sets a
    /// date finer than a millisecond.
    pub fn same_as(&self, other: &TaskDate) -> bool {
        self.has_time == other.has_time
            && (self.at - other.at)
                .num_microseconds()
                .is_some_and(|micros| micros.abs() < 1000)
    }

    /// The stored instant.
    pub fn at(&self) -> DateTime<Utc> {
        self.at
    }

    /// Whether the instant's time of day was set.
    pub fn has_time(&self) -> bool {
        self.has_time
    }

    /// When the sweep first looks at this date: its moment when it has a time;
    /// for a whole-day date, the earliest its 9:00 can be in any time zone,
    /// since only the sweep reads the owner's zone.
    pub fn wake_at(&self) -> DateTime<Utc> {
        if self.has_time {
            self.at
        } else {
            self.at - Duration::hours(i64::from(24 - WHOLE_DAY_FIRE_HOUR))
        }
    }

    /// Whether this is a whole day held at 00:00 UTC of the day it names
    /// ([`DateValue::is_stored_day`]).
    pub fn is_stored_day(&self) -> bool {
        !self.has_time && DateValue::new(self.at).is_stored_day()
    }

    /// The latest this date can fire, in any time zone: for a whole-day
    /// date, 9:00 is at most 9 hours after its stored instant, and an hour
    /// more on a day the end of daylight saving time lengthens. A whole day
    /// held at 00:00 UTC can fire at 9:00 on that date as far west as
    /// UTC-12, 21 hours after it (see [`Self::fires_at`]).
    pub fn latest_fire(&self) -> DateTime<Utc> {
        if self.has_time {
            self.at
        } else if self.is_stored_day() {
            self.at + Duration::hours(i64::from(WHOLE_DAY_FIRE_HOUR) + WESTMOST_OFFSET_HOURS + 1)
        } else {
            self.at + Duration::hours(i64::from(WHOLE_DAY_FIRE_HOUR + 1))
        }
    }

    /// The moment this date arrives. A date with a time arrives then. A
    /// whole-day date arrives at 9:00 on the day it shows as in `zone`, its
    /// owner's time zone; without one, at 9:00 on the day it was picked, in
    /// the zone it was picked in (see [`picked_day_fire`]). With
    /// `calendar_days` (the owner's whole-day dates rollout), a whole day
    /// held at 00:00 UTC shows as the date it names in every zone.
    pub fn fires_at(&self, zone: Option<Tz>, calendar_days: bool) -> DateTime<Utc> {
        if self.has_time {
            return self.at;
        }
        let as_named = calendar_days && self.is_stored_day();
        let in_zone = zone.and_then(|zone| {
            let day = if as_named {
                self.at.date_naive()
            } else {
                self.at.with_timezone(&zone).date_naive()
            };
            zone.from_local_datetime(&day.and_time(FIRE_TIME))
                .earliest()
                .map(|fire| fire.with_timezone(&Utc))
        });
        in_zone.unwrap_or_else(|| picked_day_fire(self.at))
    }
}

impl From<DateValue> for TaskDate {
    fn from(value: DateValue) -> Self {
        Self::new(value.at(), value.has_time())
    }
}

/// 9:00 on the day a whole-day date was picked, in the zone it was picked in.
///
/// The web app stores a whole-day date at the picker's local start of that
/// day (00:00) or end of it (23:59:59.999), so the instant's UTC time of day
/// gives the zone's offset, and with it the day. An instant of neither shape
/// (another client's whole-day date) reads as its day in UTC.
fn picked_day_fire(at: DateTime<Utc>) -> DateTime<Utc> {
    let offset = picked_offset(at).unwrap_or_else(|| Utc.fix());
    let day = at.with_timezone(&offset).date_naive();
    offset
        .from_local_datetime(&day.and_time(FIRE_TIME))
        .single()
        .map_or(at, |fire| fire.with_timezone(&Utc))
}

/// The offset of the zone a whole-day date was picked in, read from its
/// instant being that zone's 00:00 or 23:59:59.999.
fn picked_offset(at: DateTime<Utc>) -> Option<FixedOffset> {
    let utc_seconds = i64::from(at.num_seconds_from_midnight());
    let local_seconds = if at.nanosecond() == 0 && utc_seconds % OFFSET_STEP_SECONDS == 0 {
        0
    } else if at.nanosecond() >= 999_000_000 && (utc_seconds + 1) % OFFSET_STEP_SECONDS == 0 {
        SECONDS_PER_DAY - 1
    } else {
        return None;
    };
    let east = (local_seconds - utc_seconds).rem_euclid(SECONDS_PER_DAY);
    let east = if east >= FIRST_WESTERN_OFFSET {
        east - SECONDS_PER_DAY
    } else {
        east
    };
    FixedOffset::east_opt(i32::try_from(east).ok()?)
}

/// A date as an event or the backfill set it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduledDate {
    /// The task.
    pub task_id: Uuid,
    /// Which of its dates.
    pub kind: TaskDateKind,
    /// The value set.
    pub date: TaskDate,
    /// When it was set: the property row's update time.
    pub set_at: DateTime<Utc>,
}

/// A change to a task's dates, from a property event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateChange {
    /// A date was set or moved.
    Set(ScheduledDate),
    /// A date was cleared. `set_at` is when, if the event says; a clear
    /// without it can't be ordered against a newer set of the date.
    Cleared {
        /// The task.
        task_id: Uuid,
        /// Which of its dates.
        kind: TaskDateKind,
        /// When the date was cleared, if the event says.
        set_at: Option<DateTime<Utc>>,
    },
    /// Every property of the task was removed. The event carries no time.
    AllCleared {
        /// The task.
        task_id: Uuid,
    },
}

/// A firing the sweep claimed: the row as it was scheduled, and the claim
/// that fences every write the sweep makes to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaimedFiring {
    /// The task.
    pub task_id: Uuid,
    /// Which of its dates.
    pub kind: TaskDateKind,
    /// How long before the date it fires; always 0 until offsets exist.
    pub minutes_before: u32,
    /// The date as scheduled.
    pub date: TaskDate,
    /// When that date was set.
    pub set_at: DateTime<Utc>,
    /// When the row was due to wake: the moment it was last planned for, or
    /// the moment a firing of it was for ([`super::ports::FiringRepo::pin`]),
    /// which a retry keeps.
    pub wake_at: DateTime<Utc>,
    /// Whether an earlier claim of the row ended without rescheduling,
    /// rewriting or finishing it: a firing put back after a failure
    /// ([`super::ports::FiringRepo::hold`]), or a claim whose sweep stopped.
    pub retry: bool,
    /// This claim; a write fenced by it does nothing once the row changed.
    pub claim: Uuid,
}

/// A task as it stands when one of its dates comes due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentTask {
    /// Who owns it; a whole-day date fires at 9:00 in their time zone.
    pub owner: Owner,
    /// Whether it is in the Trash.
    pub trashed: bool,
    /// Its authoritative status category; unknown metadata stays unfinished.
    pub status_category: Option<StatusCategory>,
    /// The date the firing is for, as it stands.
    pub date: Option<TaskDate>,
}

impl CurrentTask {
    /// Completed or canceled: finished work, so its dates no longer fire.
    pub fn closed(&self) -> bool {
        self.status_category.is_some_and(StatusCategory::is_closed)
    }
}

/// A task date that arrived, handed to each handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDateFiring {
    /// The task.
    pub task_id: Uuid,
    /// Which of its dates.
    pub kind: TaskDateKind,
    /// How long before the date it fired; always 0 until offsets exist.
    pub minutes_before: u32,
    /// The moment it was for.
    pub fire_at: DateTime<Utc>,
    /// The task's owner.
    pub owner: Owner,
}

/// Names a firing's identity: random, fixed, used for nothing else.
const FIRING_NAMESPACE: Uuid = Uuid::from_u128(0x5f1c_2a8e_7d43_4b09_9c61_0e2f_8a7b_d354);

impl TaskDateFiring {
    /// The firing's identity, the same on every retry and on every instance:
    /// a UUIDv7 stamped with its moment, so handlers that deduplicate by id
    /// (routine event admission) handle it once.
    pub fn id(&self) -> Uuid {
        let name = format!(
            "{}:{}:{}:{}",
            self.task_id,
            self.kind,
            self.minutes_before,
            self.fire_at.timestamp_micros()
        );
        let hashed = Uuid::new_v5(&FIRING_NAMESPACE, name.as_bytes());
        let mut random = [0_u8; 10];
        random.copy_from_slice(&hashed.as_bytes()[6..16]);
        let millis = u64::try_from(self.fire_at.timestamp_millis()).unwrap_or_default();
        uuid::Builder::from_unix_timestamp_millis(millis, &random).into_uuid()
    }
}
