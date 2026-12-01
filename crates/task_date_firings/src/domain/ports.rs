//! What the schedule and the sweep need from outside.

use std::future::Future;

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use uuid::Uuid;

use super::models::{
    ClaimedFiring, CurrentTask, ScheduledDate, TaskDate, TaskDateFiring, TaskDateKind,
};

/// The schedule of task dates still ahead.
pub trait FiringRepo: Send + Sync + 'static {
    /// Schedule a date, unless the row already holds one set later. Answers
    /// whether it was written. A write clears any claim on the row.
    fn upsert(&self, date: &ScheduledDate) -> impl Future<Output = Result<bool, Report>> + Send;

    /// Forget one of a task's dates; with `set_before`, only a row set no
    /// later than that, so an older event never removes a newer date.
    fn remove(
        &self,
        task_id: Uuid,
        kind: TaskDateKind,
        set_before: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Forget every date of a task.
    fn remove_task(&self, task_id: Uuid) -> impl Future<Output = Result<(), Report>> + Send;

    /// Claim up to `limit` rows whose wake time has come, earliest first,
    /// skipping rows another sweep holds unless its claim was made before
    /// `lease_expired_before`.
    fn claim_due(
        &self,
        now: DateTime<Utc>,
        limit: u16,
        lease_expired_before: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<ClaimedFiring>, Report>> + Send;

    /// Write a claimed row's date, set time and wake time and release it.
    /// Does nothing if the row changed since the claim.
    fn reschedule(
        &self,
        firing: &ClaimedFiring,
        date: TaskDate,
        set_at: DateTime<Utc>,
        wake_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Delete a claimed row, done with. Does nothing if the row changed since
    /// the claim: a date moved meanwhile stays scheduled.
    fn finish(&self, firing: &ClaimedFiring) -> impl Future<Output = Result<(), Report>> + Send;

    /// The earliest wake time among unclaimed rows.
    fn next_wake(&self) -> impl Future<Output = Result<Option<DateTime<Utc>>, Report>> + Send;
}

/// Reads a task as it stands, by id, as the system.
pub trait CurrentTasks: Send + Sync + 'static {
    /// The task with the date `kind` as it stands; `None` once the task no
    /// longer exists.
    fn current(
        &self,
        task_id: Uuid,
        kind: TaskDateKind,
    ) -> impl Future<Output = Result<Option<CurrentTask>, Report>> + Send;
}

/// The time zones of task owners.
pub trait OwnerZones: Send + Sync + 'static {
    /// The owner's time zone, when known. A failed lookup is `None`, and the
    /// date falls back to the zone it was picked in.
    fn zone(&self, owner: &MacroUserIdStr<'static>) -> impl Future<Output = Option<Tz>> + Send;
}

/// What happens when a task date arrives: a routine trigger, a notification.
pub trait FiringHandler: Send + Sync + 'static {
    /// Handle a firing. It may be handed over again after a failure or a
    /// crash, always with the same [`TaskDateFiring::id`], so a handler must
    /// make a repeat do nothing.
    fn fired(&self, firing: &TaskDateFiring) -> impl Future<Output = Result<(), Report>> + Send;
}
