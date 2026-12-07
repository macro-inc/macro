//! Keeps the schedule current from date changes: a date set or moved is
//! scheduled at its new moment, a cleared one is forgotten, and a date set
//! after its moment never fires. A removal the event can't time is left to
//! the sweep, which reads the task again at once.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use rootcause::Report;
use tokio::sync::Notify;

use uuid::Uuid;

use super::models::{DateChange, TaskDateKind};
use super::ports::FiringRepo;

#[cfg(test)]
mod test;

/// A date due this soon wakes the sweep at once rather than at its next
/// poll, which may be this far away.
pub const WAKE_AHEAD: Duration = Duration::seconds(30);

/// What a change did to the schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheduled {
    /// The date is scheduled at its new value.
    Scheduled,
    /// The schedule already holds a date set later; nothing changed.
    Stale,
    /// The date was set after its moment, so it won't fire.
    Passed,
    /// The date is forgotten.
    Removed,
    /// The change can't be ordered against the date scheduled, so the sweep
    /// reads the task again now.
    Rechecked,
}

impl Scheduled {
    /// The outcome as a span field.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Stale => "stale",
            Self::Passed => "passed",
            Self::Removed => "removed",
            Self::Rechecked => "rechecked",
        }
    }
}

/// Applies date changes to the schedule.
pub struct DateSchedule<R> {
    repo: R,
    wake: Arc<Notify>,
}

impl<R: FiringRepo> DateSchedule<R> {
    /// Schedule into `repo`, waking the sweep through `wake` for a date due
    /// within [`WAKE_AHEAD`].
    pub fn new(repo: R, wake: Arc<Notify>) -> Self {
        Self { repo, wake }
    }

    /// Apply one change, read at `now`.
    #[tracing::instrument(
        name = "task_date.schedule",
        err,
        skip_all,
        fields(
            task.id = tracing::field::Empty,
            task_date.kind = tracing::field::Empty,
            outcome = tracing::field::Empty,
        )
    )]
    pub async fn apply(&self, change: DateChange, now: DateTime<Utc>) -> Result<Scheduled, Report> {
        let span = tracing::Span::current();
        let outcome = match change {
            DateChange::Set(scheduled) => {
                span.record("task.id", tracing::field::display(scheduled.task_id));
                span.record("task_date.kind", scheduled.kind.as_ref());
                if scheduled.date.latest_fire() <= scheduled.set_at {
                    self.repo
                        .remove(scheduled.task_id, scheduled.kind, scheduled.set_at)
                        .await?;
                    Scheduled::Passed
                } else if self.repo.upsert(&scheduled).await? {
                    if scheduled.date.wake_at() <= now + WAKE_AHEAD {
                        self.wake.notify_one();
                    }
                    Scheduled::Scheduled
                } else {
                    Scheduled::Stale
                }
            }
            DateChange::Cleared {
                task_id,
                kind,
                set_at,
            } => {
                span.record("task.id", tracing::field::display(task_id));
                span.record("task_date.kind", kind.as_ref());
                match set_at {
                    Some(set_at) => {
                        self.repo.remove(task_id, kind, set_at).await?;
                        Scheduled::Removed
                    }
                    None => self.recheck(task_id, Some(kind), now).await?,
                }
            }
            DateChange::AllCleared { task_id } => {
                span.record("task.id", tracing::field::display(task_id));
                self.recheck(task_id, None, now).await?
            }
        };
        span.record("outcome", outcome.as_str());
        Ok(outcome)
    }

    // An event without a time may be older than a date set since; the sweep
    // reads the task and drops the row only if the date is gone.
    async fn recheck(
        &self,
        task_id: Uuid,
        kind: Option<TaskDateKind>,
        now: DateTime<Utc>,
    ) -> Result<Scheduled, Report> {
        self.repo.recheck(task_id, kind, now).await?;
        self.wake.notify_one();
        Ok(Scheduled::Rechecked)
    }
}
