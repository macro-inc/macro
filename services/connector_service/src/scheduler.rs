//! The background jobs: token refresh, session expiry and webhook delivery.
//!
//! Each job is one tokio task on its own interval. A round runs to the end
//! before the next can start, so a job never overlaps itself within an
//! instance; a slow round delays the next instead of piling up rounds.
//! Across instances, `refresh_due` relies on the core's `RefreshLock` and
//! delivery on the outbox's row leases. A failed round is logged and the job
//! tries again next round. Each round is one root span
//! (`connector.scheduler.round`, field `job`).

#[cfg(test)]
mod test;

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use connector_core::model::Result;
use connector_core::ports::inbound::Housekeeping;
use connector_outbound::events::WebhookDelivery;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument;

/// One kind of scheduled work.
pub trait Job: Send + Sync + 'static {
    /// The `job` field of each round's span.
    const NAME: &'static str;

    /// Does one round; returns how many items it handled.
    fn run_round(&self) -> impl Future<Output = Result<usize>> + Send;
}

/// `Housekeeping::refresh_due(horizon, limit)`.
pub struct RefreshDue {
    pub housekeeping: Arc<dyn Housekeeping>,
    pub horizon_secs: u64,
    pub limit: usize,
}

impl Job for RefreshDue {
    const NAME: &'static str = "refresh_due";

    fn run_round(&self) -> impl Future<Output = Result<usize>> + Send {
        self.housekeeping.refresh_due(self.horizon_secs, self.limit)
    }
}

/// `Housekeeping::expire_sessions`.
pub struct ExpireSessions {
    pub housekeeping: Arc<dyn Housekeeping>,
}

impl Job for ExpireSessions {
    const NAME: &'static str = "expire_sessions";

    fn run_round(&self) -> impl Future<Output = Result<usize>> + Send {
        self.housekeeping.expire_sessions()
    }
}

/// `WebhookDelivery::deliver_due(limit)`: the events outbox to Macro.
pub struct DeliverEvents {
    pub delivery: WebhookDelivery,
    pub limit: usize,
}

impl Job for DeliverEvents {
    const NAME: &'static str = "deliver_events";

    fn run_round(&self) -> impl Future<Output = Result<usize>> + Send {
        self.delivery.deliver_due(self.limit)
    }
}

/// Starts `job` on `tracker`, a round every `interval` (the first at once),
/// until `cancel`. A round in progress at cancellation finishes first.
pub fn spawn<J: Job>(tracker: &TaskTracker, cancel: CancellationToken, interval: Duration, job: J) {
    tracing::info!(
        job = J::NAME,
        interval_secs = interval.as_secs(),
        "scheduled job started"
    );
    tracker.spawn(run(job, interval, cancel));
}

async fn run<J: Job>(job: J, interval: Duration, cancel: CancellationToken) {
    let mut ticks = tokio::time::interval(interval);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        // Biased: once cancelled, never start another round, even when a
        // tick is due at the same moment.
        tokio::select! {
            biased;
            () = cancel.cancelled() => return,
            _ = ticks.tick() => {}
        }
        round(&job).await;
    }
}

/// One round in its own root span: never parented on the loop, so each
/// round is its own trace.
async fn round<J: Job>(job: &J) {
    let span = tracing::info_span!(
        parent: None,
        "connector.scheduler.round",
        job = J::NAME,
        handled = tracing::field::Empty,
    );

    async {
        match job.run_round().await {
            Ok(handled) => {
                tracing::Span::current().record("handled", handled);
            }
            Err(error) => {
                tracing::warn!(
                    job = J::NAME,
                    error = ?error,
                    "scheduled round failed; retrying next round"
                );
            }
        }
    }
    .instrument(span)
    .await;
}
