//! Ports (trait contracts) for the time tracking domain.

use std::future::Future;

use chrono::{DateTime, SubsecRound, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

#[cfg(test)]
mod test;

use crate::domain::{
    models::{EntryValues, LoggedTime, NewEntryRow, RunningTimer, TimeEntry, TimeEntryCursor},
    planned::{
        DayRange, NewSessionRow, PlannedSession, PlannedSessionCursor, ReplacedSession,
        SessionRange, SessionSpan,
    },
    report::{ExportEntry, ReportTask, SummarySum, TimeBreakdown, TimePeriod},
};

/// Source of the current time, injected so timer limits can be tested.
pub trait Clock: Send + Sync + 'static {
    /// The current instant.
    fn now(&self) -> DateTime<Utc>;
}

/// The real clock, read at Postgres's microsecond precision, so the instant a
/// start returns is the one a later read of the stored timer returns.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now().trunc_subsecs(6)
    }
}

/// Whether time tracking is on for a person.
///
/// Object-safe through `async_trait` so the composition root can choose the
/// rollout source (a feature flag, or a fixed answer) without a type parameter.
#[async_trait::async_trait]
pub trait TimeTrackingRollout: Send + Sync {
    /// True when the person may write time; any failure to decide is false.
    async fn enabled_for(&self, user_id: &MacroUserIdStr<'_>) -> bool;
}

/// What changed in a person's time tracking. Their open sessions read it
/// again; nothing else travels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeTrackingChange {
    /// Their running timer started, stopped or was discarded.
    pub timer: bool,
    /// The task whose entries or planned sessions changed, when any did.
    pub task_id: Option<String>,
    /// Their planned sessions changed: one was planned, moved, removed,
    /// logged, or replaced by a stopped timer's entry.
    pub planned_sessions: bool,
}

/// Tells every open session of a person (another tab, their phone) that their
/// time tracking changed, so each reads it again.
pub trait TimeTrackingUpdates: Send + Sync + 'static {
    /// Best effort, after the change committed: a failure is logged by the
    /// adapter, never returned, and a session that misses it reads again when
    /// it reconnects.
    fn changed(&self, user_id: &MacroUserIdStr<'static>, change: TimeTrackingChange);
}

/// What the domain needs to know about a repository failure.
pub trait RepositoryError: std::error::Error + Send + Sync + 'static {
    /// The write gave up waiting for another write on the same task or timer;
    /// retrying may succeed.
    fn is_contended(&self) -> bool;
}

impl RepositoryError for std::convert::Infallible {
    fn is_contended(&self) -> bool {
        match *self {}
    }
}

/// Result of storing a typed entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InsertEntryOutcome {
    /// Stored, with the task's new Time logged.
    Inserted(LoggedTime),
    /// An entry with that id already exists, unchanged: a replay, or a collision.
    Existing(TimeEntry),
    /// The task is not a live task.
    TaskUnavailable,
}

/// Result of changing an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateEntryOutcome {
    /// Written, with the task's new Time logged.
    Written(LoggedTime),
    /// The entry changed since the caller read it; nothing was written.
    Changed,
    /// The entry no longer exists.
    EntryMissing,
    /// The entry's task is not a live task.
    TaskUnavailable,
}

/// Result of deleting an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteEntryOutcome {
    /// Deleted, with the task's new Time logged.
    Deleted(u32),
    /// The entry no longer exists.
    EntryMissing,
    /// The entry's task is not a live task.
    TaskUnavailable,
}

/// What starting a timer does with the person's timer already running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviousTimer<'a> {
    /// Stop it and save this entry, whose id is the timer's.
    Stop(&'a NewEntryRow),
    /// Remove the timer with this id and save nothing: it ran too short to
    /// round to a minute.
    Drop(Uuid),
}

impl PreviousTimer<'_> {
    /// The id of the running timer this ends.
    pub fn timer_id(&self) -> Uuid {
        match self {
            Self::Stop(row) => row.id,
            Self::Drop(timer_id) => *timer_id,
        }
    }
}

/// Result of starting a timer.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "returned once per write and matched at once; boxing would only move the entry"
)]
pub enum StartTimerOutcome {
    /// The new timer runs; the previous one's entry was saved with it.
    Started {
        /// The previous timer's entry.
        stopped: Option<LoggedTime>,
        /// The planned session that entry replaced, as it stood.
        replaced_session: Option<ReplacedSession>,
    },
    /// The person's timer is no longer the one the request expected.
    TimerChanged,
    /// The task is not a live task.
    TaskUnavailable,
    /// The new timer's id is another running timer's or an entry's, or the
    /// stopped timer's id is another entry's; nothing changed.
    IdTaken,
    /// The planned session to start from is not the person's, or not on the
    /// timer's task, or the one to restore under that id was logged; nothing
    /// changed.
    SessionUnavailable,
}

/// Result of stopping a timer.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "returned once per write and matched at once; boxing would only move the entry"
)]
pub enum StopTimerOutcome {
    /// The timer is gone and its entry saved.
    Stopped {
        /// The entry and its task's Time logged.
        logged: LoggedTime,
        /// The planned session the entry replaced.
        replaced_session_id: Option<Uuid>,
    },
    /// The timer was no longer running.
    TimerGone,
    /// Another entry already has the timer's id; the timer keeps running.
    IdTaken,
}

/// Outbound persistence for entries and timers.
///
/// Every write that adds, changes or removes an entry rewrites its task's Time
/// logged from the sum of the task's entries, in the same transaction, after
/// taking that task's lock, so concurrent writes on one task cannot leave a
/// stale total.
pub trait TimeTrackingRepository: Send + Sync + 'static {
    /// The error type returned by repository operations.
    type Err: RepositoryError;

    /// Up to `limit` of the task's entries, newest day first, then newest id,
    /// strictly after `after`.
    fn entries(
        &self,
        task_id: &str,
        limit: u16,
        after: Option<TimeEntryCursor>,
    ) -> impl Future<Output = Result<Vec<TimeEntry>, Self::Err>> + Send;

    /// The task's Time logged; zero when it has none.
    fn task_total(&self, task_id: &str) -> impl Future<Output = Result<u32, Self::Err>> + Send;

    /// One entry by id.
    fn entry(&self, id: Uuid) -> impl Future<Output = Result<Option<TimeEntry>, Self::Err>> + Send;

    /// Store a typed entry unless an entry with its id exists. Only a live task
    /// takes new entries.
    fn insert_entry(
        &self,
        row: &NewEntryRow,
    ) -> impl Future<Output = Result<InsertEntryOutcome, Self::Err>> + Send;

    /// Replace the values of `user_id`'s entry `id`, unless it changed since
    /// the caller read it at `read_updated_at`. Only a live task's entries change.
    fn update_entry(
        &self,
        id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        values: &EntryValues,
        read_updated_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<UpdateEntryOutcome, Self::Err>> + Send;

    /// Delete `user_id`'s entry `id`, returning the task's new Time logged.
    /// Only a live task's entries are deleted.
    fn delete_entry(
        &self,
        id: Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<DeleteEntryOutcome, Self::Err>> + Send;

    /// The person's running timer.
    fn timer(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<RunningTimer>, Self::Err>> + Send;

    /// In one transaction: end the person's running timer `previous` (saving
    /// its entry, whose id is that timer's, or dropping it), then start
    /// `timer`. With no `previous`, the person must have no timer. When their
    /// timer is not the expected one, nothing changes. Only a live task takes
    /// a timer. With `restore`, the timer's planned session is planned again
    /// over that span first, under its id, when no session has that id.
    fn start_timer(
        &self,
        user_id: &MacroUserIdStr<'_>,
        timer: &RunningTimer,
        previous: Option<PreviousTimer<'_>>,
        restore: Option<SessionSpan>,
    ) -> impl Future<Output = Result<StartTimerOutcome, Self::Err>> + Send;

    /// In one transaction: remove the person's timer whose id is `row.id` and
    /// store `row` as its entry. A trashed task's timer still stops.
    fn stop_timer(
        &self,
        row: &NewEntryRow,
    ) -> impl Future<Output = Result<StopTimerOutcome, Self::Err>> + Send;

    /// Remove the person's timer `timer_id` without saving anything; false
    /// when it was no longer running.
    fn discard_timer(
        &self,
        user_id: &MacroUserIdStr<'_>,
        timer_id: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// Result of storing a planned session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InsertSessionOutcome {
    /// Stored.
    Inserted(PlannedSession),
    /// A session with that id already exists, unchanged: a replay, or a collision.
    Existing(PlannedSession),
    /// The task is not a live task.
    TaskUnavailable,
    /// An entry has the id: the session was logged, so a replay of its plan
    /// does not plan it again. Nothing was stored.
    Logged,
}

/// Result of moving a planned session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveSessionOutcome {
    /// Moved.
    Moved(PlannedSession),
    /// The session no longer exists.
    SessionMissing,
    /// The session's task is not a live task.
    TaskUnavailable,
}

/// Result of removing a planned session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoveSessionOutcome {
    /// Removed.
    Removed,
    /// The session no longer exists.
    SessionMissing,
    /// The session's task is not a live task.
    TaskUnavailable,
}

/// Result of logging a planned session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogSessionOutcome {
    /// The session is gone and its entry saved, with the task's new Time logged.
    Logged(LoggedTime),
    /// The session moved since the caller read it; nothing changed.
    Changed,
    /// The session no longer exists.
    SessionMissing,
    /// The session's task is not a live task.
    TaskUnavailable,
    /// Another entry already has the session's id; nothing changed.
    IdTaken,
}

/// Outbound persistence for planned sessions, and the reads that list a
/// person's sessions and entries over a span. Reads list only live tasks.
pub trait PlannedSessionRepository: Send + Sync + 'static {
    /// The error type returned by repository operations.
    type Err: RepositoryError;

    /// One session by id.
    fn session(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<PlannedSession>, Self::Err>> + Send;

    /// Up to `limit` of the person's sessions on the task, earliest start
    /// first, then lowest id, strictly after `after`, and ending after `from`.
    fn task_sessions(
        &self,
        task_id: &str,
        user_id: &MacroUserIdStr<'_>,
        limit: u16,
        after: Option<PlannedSessionCursor>,
        from: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<Vec<PlannedSession>, Self::Err>> + Send;

    /// Up to `limit` of the person's sessions overlapping the span on live
    /// tasks, earliest start first.
    fn sessions_between(
        &self,
        user_id: &MacroUserIdStr<'_>,
        range: SessionRange,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<PlannedSession>, Self::Err>> + Send;

    /// Up to `limit` of the person's own entries on the days, on live tasks,
    /// oldest day first.
    fn entries_between(
        &self,
        user_id: &MacroUserIdStr<'_>,
        days: DayRange,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<TimeEntry>, Self::Err>> + Send;

    /// Store a session unless one with its id exists. Only a live task takes
    /// new sessions.
    fn insert_session(
        &self,
        row: &NewSessionRow,
    ) -> impl Future<Output = Result<InsertSessionOutcome, Self::Err>> + Send;

    /// Give `user_id`'s session `id` a new span. Only a live task's sessions move.
    fn move_session(
        &self,
        id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        span: SessionSpan,
    ) -> impl Future<Output = Result<MoveSessionOutcome, Self::Err>> + Send;

    /// Remove `user_id`'s session `id`. Only a live task's sessions are removed.
    fn remove_session(
        &self,
        id: Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<RemoveSessionOutcome, Self::Err>> + Send;

    /// In one transaction: remove the session `session` names, unless it moved
    /// since it was read, and store `row`, its entry, under the session's id,
    /// rewriting the task's Time logged. Only a live task's sessions are logged.
    fn log_session(
        &self,
        session: &PlannedSession,
        row: &NewEntryRow,
    ) -> impl Future<Output = Result<LogSessionOutcome, Self::Err>> + Send;

    /// While the task's Status is Completed or Canceled, remove its sessions,
    /// everyone's, that start after both `after` and that Status's last
    /// change, and name each person who had one, once. A task open again
    /// keeps its sessions.
    fn release_sessions(
        &self,
        task_id: &str,
        after: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;
}

/// Which copy of the data a report reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportRead {
    /// The latest writes, for what is read again after a change: a total the
    /// person just changed must show the change.
    Latest,
    /// A copy that may lag the latest writes by seconds.
    MayLag,
}

/// Where a report finds a project's tasks.
pub trait ProjectTasks: Send + Sync + 'static {
    /// The error type returned by the lookup.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The first `limit` tasks whose Project property names the project, in
    /// id order, whether or not the caller can see them.
    fn project_task_ids(
        &self,
        project_id: Uuid,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<String>, Self::Err>> + Send;
}

/// The entries a report reads: those on `task_ids` (live tasks the caller can
/// see) in `period`, and only `people`'s when given.
#[derive(Debug, Clone, Copy)]
pub struct ReportFilter<'a> {
    /// Live tasks the caller can see.
    pub task_ids: &'a [String],
    /// Only these people's entries; everyone's when absent.
    pub people: Option<&'a [MacroUserIdStr<'static>]>,
    /// The days.
    pub period: TimePeriod,
}

/// Outbound reads behind reports. Every read is bounded by its arguments,
/// planned for them, and gives up after a statement timeout.
pub trait TimeReportRepository: Send + Sync + 'static {
    /// The error type returned by repository operations.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The current members of the person's team, the person included, in id
    /// order; only the person when they have no team.
    fn team_members(
        &self,
        user_id: &MacroUserIdStr<'static>,
        read: ReportRead,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;

    /// The first `limit` tasks, in id order, that any of `people` logged time
    /// on in the period.
    fn people_task_ids(
        &self,
        people: &[MacroUserIdStr<'static>],
        period: TimePeriod,
        limit: u16,
        read: ReportRead,
    ) -> impl Future<Output = Result<Vec<String>, Self::Err>> + Send;

    /// The tasks that are out of the Trash, with their names, in id order.
    /// The access check keeps trashed documents, so reports pass only these
    /// to the reads below.
    fn live_tasks(
        &self,
        task_ids: &[String],
        read: ReportRead,
    ) -> impl Future<Output = Result<Vec<ReportTask>, Self::Err>> + Send;

    /// The filtered entries summed as the breakdown groups them: the whole
    /// period, each group, and with a second grouping each group's split and
    /// that grouping's totals.
    fn summary_sums(
        &self,
        filter: ReportFilter<'_>,
        breakdown: TimeBreakdown,
        read: ReportRead,
    ) -> impl Future<Output = Result<Vec<SummarySum>, Self::Err>> + Send;

    /// Up to `limit` filtered entries, oldest day first.
    fn export_entries(
        &self,
        filter: ReportFilter<'_>,
        limit: u16,
        read: ReportRead,
    ) -> impl Future<Output = Result<Vec<ExportEntry>, Self::Err>> + Send;
}
