//! The Postgres `time_entry_source` enum, mirroring the domain's
//! [`time_tracking_core::models::TimeEntrySource`] so the core carries no
//! SQLx derive. Queries name it `TimeEntrySource`, so it keeps that name.

use time_tracking_core::models::TimeEntrySource as DomainTimeEntrySource;

/// How a time entry was made, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "time_entry_source", rename_all = "lowercase")]
pub(crate) enum TimeEntrySource {
    /// Typed by a person.
    Manual,
    /// Saved when a timer stopped.
    Timer,
}

impl From<TimeEntrySource> for DomainTimeEntrySource {
    fn from(source: TimeEntrySource) -> Self {
        match source {
            TimeEntrySource::Manual => Self::Manual,
            TimeEntrySource::Timer => Self::Timer,
        }
    }
}

impl From<DomainTimeEntrySource> for TimeEntrySource {
    fn from(source: DomainTimeEntrySource) -> Self {
        match source {
            DomainTimeEntrySource::Manual => Self::Manual,
            DomainTimeEntrySource::Timer => Self::Timer,
        }
    }
}
