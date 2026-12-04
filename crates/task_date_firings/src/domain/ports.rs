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

    /// Forget one of a task's dates if it was set no later than
    /// `set_before`, so an older event never removes a newer date.
    fn remove(
        &self,
        task_id: Uuid,
        kind: TaskDateKind,
        set_before: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Make a task's rows (only `kind`'s, if given) due by `now`, so the
    /// sweep reads the task again: for a change that can't be ordered
    /// against the date the row holds. A row due earlier keeps its wake.
    fn recheck(
        &self,
        task_id: Uuid,
        kind: Option<TaskDateKind>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Claim up to `limit` rows whose wake time has come, earliest first,
    /// skipping rows another sweep holds unless its claim was made before
    /// `lease_expired_before`. A row claimed before and not released since
    /// comes back as a retry ([`ClaimedFiring::retry`]).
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

    /// Keep a claimed row as scheduled, its wake included, under a claim
    /// restamped at `claimed_at`, so it can be claimed again only once that
    /// claim's lease lapses. Does nothing if the row changed since the claim.
    fn hold(
        &self,
        firing: &ClaimedFiring,
        claimed_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Set a claimed row's wake to `wake_at`, the moment it is about to fire
    /// for, keeping the claim, so a retry after a failure fires for that
    /// moment. Returns false, changing nothing, if the row changed since the
    /// claim.
    fn pin(
        &self,
        firing: &ClaimedFiring,
        wake_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, Report>> + Send;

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
