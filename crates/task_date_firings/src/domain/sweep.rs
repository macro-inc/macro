//! One round of the sweep: claim the rows whose wake time has come, check each
//! against its task as it stands, and hand the dates that arrived to the
//! handler.
//!
//! A row is a schedule, not the truth. The sweep reads the task's date again
//! by id: a date an event never corrected is rescheduled from its current
//! value, a whole-day date first woken at its earliest possible 9:00 moves
//! to its owner's, and only a date whose moment has come fires.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use model_owner::Owner;
use properties::domain::ports::{WholeDayDates, WholeDayDatesOff};
use rootcause::Report;
use tracing::Instrument as _;

use super::models::{ClaimedFiring, LATENESS_BOUND, TaskDateFiring};
use super::ports::{CurrentTasks, FiringHandler, FiringRepo, OwnerZones};

#[cfg(test)]
mod test;

/// Rows one round claims.
pub const CLAIM_BATCH: u16 = 50;

/// A claim older than this belongs to a sweep that died, and another may
/// take the row over.
pub const CLAIM_LEASE: Duration = Duration::minutes(5);

/// How long a firing whose handler failed waits before it is tried again,
/// until [`LATENESS_BOUND`] drops it. The row keeps its wake meanwhile: the
/// claim is held, so the retry never moves the moment lateness counts from.
pub const RETRY_AFTER: Duration = Duration::seconds(30);

/// What became of one claimed row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FiringOutcome {
    /// Its date arrived and the handler took it.
    Fired,
    /// Its moment is still ahead; it wakes again then.
    Rescheduled,
    /// Its task's date had changed without an event; scheduled from the
    /// date as it stands.
    Corrected,
    /// The handler or a write failed; tried again after [`RETRY_AFTER`].
    Failed,
    /// The row changed before it fired (a newer date, or another sweep took
    /// it over once this claim's lease ran out); left to what replaced it.
    Superseded,
    /// Done with, without firing.
    Dropped(DropReason),
}

/// Why a row was dropped without firing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropReason {
    /// The task no longer exists.
    Gone,
    /// The date was cleared.
    Cleared,
    /// The date was set after its moment.
    SetAfter,
    /// The moment, or the later one the row was planned for, passed more
    /// than [`LATENESS_BOUND`] ago.
    TooLate,
    /// The task is in the Trash.
    Trashed,
    /// The task is completed or canceled.
    Closed,
}

impl FiringOutcome {
    /// The outcome as a span field.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fired => "fired",
            Self::Rescheduled => "rescheduled",
            Self::Corrected => "corrected",
            Self::Failed => "failed",
            Self::Superseded => "superseded",
            Self::Dropped(DropReason::Gone) => "dropped_gone",
            Self::Dropped(DropReason::Cleared) => "dropped_cleared",
            Self::Dropped(DropReason::SetAfter) => "dropped_set_after",
            Self::Dropped(DropReason::TooLate) => "dropped_too_late",
            Self::Dropped(DropReason::Trashed) => "dropped_trashed",
            Self::Dropped(DropReason::Closed) => "dropped_closed",
        }
    }
}

/// What a round did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SweepRound {
    /// Rows claimed.
    pub claimed: usize,
    /// Rows that fired.
    pub fired: usize,
    /// Rows whose handler or writes failed.
    pub failed: usize,
    /// Whether the round claimed a full batch, so more may be due now.
    pub full: bool,
    /// The earliest wake time left among unclaimed rows.
    pub next_wake: Option<DateTime<Utc>>,
}

/// Sweeps the schedule into a handler.
pub struct FiringSweep<R, T, Z, H> {
    repo: R,
    tasks: T,
    zones: Z,
    handler: H,
    whole_days: Arc<dyn WholeDayDates>,
}

impl<R, T, Z, H> FiringSweep<R, T, Z, H>
where
    R: FiringRepo,
    T: CurrentTasks,
    Z: OwnerZones,
    H: FiringHandler,
{
    /// A sweep of `repo` that reads tasks through `tasks`, owners' zones
    /// through `zones`, and hands what arrives to `handler`.
    pub fn new(repo: R, tasks: T, zones: Z, handler: H) -> Self {
        Self {
            repo,
            tasks,
            zones,
            handler,
            whole_days: Arc::new(WholeDayDatesOff),
        }
    }

    /// Fire a whole day held at 00:00 UTC on the date it names for owners
    /// `whole_days` names (see [`TaskDate::fires_at`]).
    pub fn with_whole_day_dates(mut self, whole_days: Arc<dyn WholeDayDates>) -> Self {
        self.whole_days = whole_days;
        self
    }

    /// One round at `now`.
    #[tracing::instrument(
        name = "task_date.sweep",
        err,
        skip_all,
        fields(
            claimed = tracing::field::Empty,
            fired = tracing::field::Empty,
            failed = tracing::field::Empty,
        )
    )]
    pub async fn round(&self, now: DateTime<Utc>) -> Result<SweepRound, Report> {
        let claimed = self
            .repo
            .claim_due(now, CLAIM_BATCH, now - CLAIM_LEASE)
            .await?;
        let mut round = SweepRound {
            claimed: claimed.len(),
            full: claimed.len() >= usize::from(CLAIM_BATCH),
            ..SweepRound::default()
        };
        for firing in &claimed {
            match self.handle(firing, now).await {
                FiringOutcome::Fired => round.fired += 1,
                FiringOutcome::Failed => round.failed += 1,
                _ => {}
            }
        }
        round.next_wake = self.repo.next_wake().await?;
        let span = tracing::Span::current();
        span.record("claimed", round.claimed);
        span.record("fired", round.fired);
        span.record("failed", round.failed);
        Ok(round)
    }

    /// Handle one claimed row in its own span, searchable by task id. A
    /// failure puts the row back to be tried again after [`RETRY_AFTER`].
    async fn handle(&self, firing: &ClaimedFiring, now: DateTime<Utc>) -> FiringOutcome {
        let span = tracing::info_span!(
            "task_date.fire",
            task.id = %firing.task_id,
            task_date.kind = firing.kind.as_ref(),
            task_date.minutes_before = firing.minutes_before,
            task_date.fire_at = tracing::field::Empty,
            task_date.late_ms = tracing::field::Empty,
            outcome = tracing::field::Empty,
            otel.status_code = tracing::field::Empty,
        );
        let outcome = match self.decide(firing, now).instrument(span.clone()).await {
            Ok(outcome) => outcome,
            Err(error) => {
                span.record("otel.status_code", "ERROR");
                tracing::warn!(parent: &span, error = ?error, "task date firing failed; retrying");
                let retry = self
                    .repo
                    .hold(firing, now + RETRY_AFTER - CLAIM_LEASE)
                    .await;
                if let Err(error) = retry {
                    tracing::warn!(
                        parent: &span,
                        error = ?error,
                        "task date firing not put back; its claim expires instead"
                    );
                }
                FiringOutcome::Failed
            }
        };
        span.record("outcome", outcome.as_str());
        outcome
    }

    async fn decide(
        &self,
        firing: &ClaimedFiring,
        now: DateTime<Utc>,
    ) -> Result<FiringOutcome, Report> {
        let Some(task) = self.tasks.current(firing.task_id, firing.kind).await? else {
            return self.discard(firing, DropReason::Gone).await;
        };
        let Some(date) = task.date else {
            return self.discard(firing, DropReason::Cleared).await;
        };
        // A change no event reported (or one still on its way): schedule the
        // date as it stands, as if set now, so it fires only if still ahead.
        if !date.same_as(&firing.date) {
            if date.latest_fire() <= now {
                return self.discard(firing, DropReason::SetAfter).await;
            }
            self.repo
                .reschedule(firing, date, now, date.wake_at())
                .await?;
            return Ok(FiringOutcome::Corrected);
        }

        let before = Duration::minutes(i64::from(firing.minutes_before));
        let (zone, calendar_days) = match &task.owner {
            Owner::User(owner) if !date.has_time() => {
                let zone = self.zones.zone(owner).await;
                let planned = |calendar_days| date.fires_at(zone, calendar_days) - before;
                // Only owners west of UTC see a stored day as the day before,
                // so only they need the rollout asked. A retry keeps the
                // moment it was woken for, so it fires under the same id
                // whatever the rollout answers by then. A row first claimed at
                // its planned moment asks again, so one planned before the
                // rollout changed moves, but never to a moment already past.
                let kept = [true, false]
                    .into_iter()
                    .find(|&calendar_days| firing.wake_at == planned(calendar_days))
                    .filter(|&calendar_days| firing.retry || planned(!calendar_days) <= now);
                let calendar_days = if planned(true) == planned(false) {
                    false
                } else if let Some(calendar_days) = kept {
                    calendar_days
                } else {
                    self.whole_days.enabled_for(owner).await
                };
                (zone, calendar_days)
            }
            _ => (None, false),
        };
        let fire_at = date.fires_at(zone, calendar_days) - before;
        let span = tracing::Span::current();
        span.record("task_date.fire_at", tracing::field::display(fire_at));
        if fire_at > now {
            self.repo
                .reschedule(firing, date, firing.set_at, fire_at)
                .await?;
            return Ok(FiringOutcome::Rescheduled);
        }
        span.record("task_date.late_ms", (now - fire_at).num_milliseconds());
        if fire_at <= firing.set_at {
            return self.discard(firing, DropReason::SetAfter).await;
        }
        // Late is measured from the moment the row was planned for, when
        // that is later than the date's moment now: an owner who moved to an
        // earlier zone after the sweep planned their whole-day date still
        // gets it, when the sweep wakes on time.
        if fire_at.max(firing.wake_at) < now - LATENESS_BOUND {
            return self.discard(firing, DropReason::TooLate).await;
        }
        if task.trashed {
            return self.discard(firing, DropReason::Trashed).await;
        }
        if task.closed() {
            return self.discard(firing, DropReason::Closed).await;
        }

        // A row the sweep reaches only after its moment fires for a moment
        // it wasn't woken for; keep that moment on the row for a retry.
        // Lateness already counts from it, the later of the two. An earlier
        // moment (the owner moved east) isn't kept: lateness must keep
        // counting from the wake.
        if fire_at > firing.wake_at && !self.repo.pin(firing, fire_at).await? {
            return Ok(FiringOutcome::Superseded);
        }
        let arrived = TaskDateFiring {
            task_id: firing.task_id,
            kind: firing.kind,
            minutes_before: firing.minutes_before,
            fire_at,
            owner: task.owner,
        };
        self.handler.fired(&arrived).await?;
        self.repo.finish(firing).await?;
        Ok(FiringOutcome::Fired)
    }

    async fn discard(
        &self,
        firing: &ClaimedFiring,
        reason: DropReason,
    ) -> Result<FiringOutcome, Report> {
        self.repo.finish(firing).await?;
        Ok(FiringOutcome::Dropped(reason))
    }
}
