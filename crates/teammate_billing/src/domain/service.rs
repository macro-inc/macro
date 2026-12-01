//! The teammate billing service: stamping wakes, finishing them, and turning
//! settled time into runtime time entries.

use chrono_tz::Tz;
use macro_user_id::user_id::MacroUserIdStr;
use time_tracking::domain::{
    models::{EntrySpan, RuntimeEntry, TimeTrackingError},
    service::RuntimeTimeLog,
};
use tracing::{Level, field::Empty};
use uuid::Uuid;

use super::{
    models::{BillingError, PendingSegment, WakeId, WakeStamp},
    ports::{Clock, FinishOutcome, HeldTime, StampOutcome, TaskAccess, WakeLedger},
};

/// Teammates settled per pass.
const AGENTS_PER_PASS: u16 = 100;

/// Segments logged per pass.
const SEGMENTS_PER_PASS: u16 = 200;

/// How long a segment whose write failed waits before the next try.
const RETRY_FAILED_AFTER: chrono::TimeDelta = chrono::TimeDelta::minutes(5);

/// A segment still unwritten this long after it settled counts as stuck.
const STUCK_AFTER: chrono::TimeDelta = chrono::TimeDelta::hours(1);

fn internal<E: std::error::Error + Send + Sync + 'static>(error: E) -> BillingError {
    BillingError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// What one pass of the billing worker did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PassReport {
    /// Wakes settled.
    pub settled_wakes: usize,
    /// Segments those wakes claimed.
    pub segments: usize,
    /// Time entries written.
    pub logged: usize,
    /// Segments moved to the standing task because their task was gone.
    pub moved_to_standing: usize,
    /// Segments waiting for a standing task to be registered.
    pub waiting_for_standing_task: usize,
    /// Teammates or segments that failed and wait for the next pass.
    pub failed: usize,
    /// Segments unwritten an hour after settling (no standing task, or
    /// failing): what a monitor alerts on.
    pub stuck: i64,
}

/// The teammate billing service over its ports.
pub struct TeammateBilling<L, H, A, T, C> {
    ledger: L,
    held: H,
    access: A,
    time: T,
    clock: C,
}

impl<L, H, A, T, C> TeammateBilling<L, H, A, T, C>
where
    L: WakeLedger,
    H: HeldTime,
    A: TaskAccess,
    T: RuntimeTimeLog,
    C: Clock,
{
    /// Compose the service.
    pub fn new(ledger: L, held: H, access: A, time: T, clock: C) -> Self {
        Self {
            ledger,
            held,
            access,
            time,
            clock,
        }
    }

    /// Record a model call of a teammate's wake, by the server's clock.
    #[tracing::instrument(
        name = "teammate.wake.stamp",
        skip_all,
        fields(agent.wake.id = %stamp.wake, agent.wake.job = stamp.task_id.is_some(), outcome = Empty),
        err(level = Level::WARN)
    )]
    pub async fn stamp(&self, stamp: &WakeStamp) -> Result<StampOutcome, BillingError> {
        let outcome = self
            .ledger
            .stamp(stamp, self.clock.now())
            .await
            .map_err(internal)?;
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        Ok(outcome)
    }

    /// The runtime says the wake finished.
    #[tracing::instrument(
        name = "teammate.wake.finish",
        skip_all,
        fields(agent.wake.id = %wake, outcome = Empty),
        err(level = Level::WARN)
    )]
    pub async fn finish(
        &self,
        agent: &MacroUserIdStr<'_>,
        wake: WakeId,
        time_zone: Option<Tz>,
    ) -> Result<FinishOutcome, BillingError> {
        let outcome = self
            .ledger
            .finish(agent, wake, time_zone, self.clock.now())
            .await
            .map_err(internal)?;
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        Ok(outcome)
    }

    /// Set the task the teammate's replies go on; it must be one the
    /// teammate can edit.
    #[tracing::instrument(
        name = "teammate.standing_task.set",
        skip_all,
        fields(task_id = %task_id),
        err(level = Level::INFO)
    )]
    pub async fn set_standing_task(
        &self,
        agent: &MacroUserIdStr<'_>,
        team_id: Uuid,
        task_id: &str,
    ) -> Result<(), BillingError> {
        if !self.access.can_edit(agent, task_id).await? {
            return Err(BillingError::NotFound("task"));
        }
        self.ledger
            .set_standing_task(agent, team_id, task_id)
            .await
            .map_err(internal)
    }

    /// One pass: settle the teammates whose wakes ended, then write the time
    /// entries of settled segments. A failure leaves the rest for the next
    /// pass.
    #[tracing::instrument(
        name = "teammate.billing.pass",
        skip_all,
        fields(
            settled_wakes = Empty,
            segments = Empty,
            logged = Empty,
            moved_to_standing = Empty,
            waiting_for_standing_task = Empty,
            failed = Empty,
            stuck_segments = Empty,
        ),
        err
    )]
    pub async fn run_pass(&self) -> Result<PassReport, BillingError> {
        let mut report = PassReport::default();
        let now = self.clock.now();
        let agents = self
            .ledger
            .agents_to_settle(now, AGENTS_PER_PASS)
            .await
            .map_err(internal)?;
        for agent in agents {
            match self.settle_agent(&agent).await {
                Ok((wakes, segments)) => {
                    report.settled_wakes += wakes;
                    report.segments += segments;
                }
                Err(error) => {
                    tracing::warn!(error = ?error, "could not settle a teammate's wakes");
                    report.failed += 1;
                }
            }
        }

        let pending = self
            .ledger
            .pending_segments(SEGMENTS_PER_PASS)
            .await
            .map_err(internal)?;
        for pending in pending {
            match self.log_segment(&pending).await {
                Ok(Logged::Written) => report.logged += 1,
                Ok(Logged::MovedToStanding) => report.moved_to_standing += 1,
                Ok(Logged::NoStandingTask) => report.waiting_for_standing_task += 1,
                Err(error) => {
                    tracing::warn!(error = ?error, "could not log a teammate's segment");
                    report.failed += 1;
                }
            }
        }

        report.stuck = self
            .ledger
            .stuck_segments(self.clock.now() - STUCK_AFTER)
            .await
            .map_err(internal)?;
        let span = tracing::Span::current();
        span.record("stuck_segments", report.stuck);
        span.record("settled_wakes", report.settled_wakes);
        span.record("segments", report.segments);
        span.record("logged", report.logged);
        span.record("moved_to_standing", report.moved_to_standing);
        span.record(
            "waiting_for_standing_task",
            report.waiting_for_standing_task,
        );
        span.record("failed", report.failed);
        Ok(report)
    }

    #[tracing::instrument(
        name = "teammate.billing.settle",
        skip_all,
        fields(wakes = Empty, segments = Empty, held = Empty),
        err
    )]
    async fn settle_agent(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(usize, usize), BillingError> {
        let now = self.clock.now();
        let Some(range) = self
            .ledger
            .unsettled_range(agent, now)
            .await
            .map_err(internal)?
        else {
            return Ok((0, 0));
        };
        let held = self.held.held(agent, range).await?;
        let settled = self
            .ledger
            .settle_agent(agent, now, &held)
            .await
            .map_err(internal)?;
        let segments = settled.iter().map(|wake| wake.segments.len()).sum();
        let span = tracing::Span::current();
        span.record("wakes", settled.len());
        span.record("segments", segments);
        span.record("held", held.len());
        Ok((settled.len(), segments))
    }

    #[tracing::instrument(
        name = "teammate.billing.log_segment",
        skip_all,
        fields(
            agent.wake.id = %pending.segment.wake,
            task_id = Empty,
            entry_id = %pending.segment.entry_id(),
            seconds = pending.segment.stretch.length().num_seconds(),
            outcome = Empty,
        ),
        err
    )]
    async fn log_segment(&self, pending: &PendingSegment) -> Result<Logged, BillingError> {
        let span = tracing::Span::current();
        let segment = &pending.segment;
        let Some(task_id) = &pending.task_id else {
            span.record("outcome", "no_standing_task");
            return Ok(Logged::NoStandingTask);
        };
        span.record("task_id", task_id.as_str());
        let entry = RuntimeEntry {
            id: segment.entry_id(),
            wake_id: segment.wake.0,
            task_id: task_id.clone(),
            agent_user_id: pending.agent.clone(),
            date: segment.date,
            span: EntrySpan {
                started_at: segment.stretch.start,
                ended_at: segment.stretch.end,
            },
            note: None,
        };
        match self.time.record_runtime_entry(entry).await {
            Ok(logged) => {
                self.ledger
                    .segment_logged(segment.wake, segment.stretch.start, logged.entry.id)
                    .await
                    .map_err(internal)?;
                span.record("outcome", "logged");
                Ok(Logged::Written)
            }
            Err(TimeTrackingError::NotFound(_))
                if matches!(segment.task, super::models::SegmentTask::Job(_)) =>
            {
                self.ledger
                    .segment_to_standing(segment.wake, segment.stretch.start)
                    .await
                    .map_err(internal)?;
                span.record("outcome", "moved_to_standing");
                Ok(Logged::MovedToStanding)
            }
            Err(error) => {
                span.record("outcome", "failed");
                // Parked for a while, so one bad segment never holds up the rest.
                self.ledger
                    .segment_failed(
                        segment.wake,
                        segment.stretch.start,
                        self.clock.now() + RETRY_FAILED_AFTER,
                    )
                    .await
                    .map_err(internal)?;
                Err(BillingError::Internal(
                    rootcause::Report::new(error).into_dynamic(),
                ))
            }
        }
    }
}

/// What logging one segment did.
enum Logged {
    Written,
    MovedToStanding,
    NoStandingTask,
}
