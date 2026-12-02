//! The sweep's loop: a round, then sleep until the next wake time, a poll
//! interval, or a wake from this process's consumer, whichever comes first.
//! Every instance runs one; claims keep each firing to one of them.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use task_date_firings_core::ports::{CurrentTasks, FiringHandler, FiringRepo, OwnerZones};
use task_date_firings_core::sweep::FiringSweep;

/// The longest the loop sleeps: how soon it notices a row another instance's
/// consumer scheduled, or a claim whose sweep died.
pub const POLL_INTERVAL: Duration = Duration::from_secs(30);

/// Sweep until `shutdown`, waking early through `wake`.
pub async fn run_task_date_sweeper<R, T, Z, H>(
    sweep: FiringSweep<R, T, Z, H>,
    wake: Arc<Notify>,
    shutdown: CancellationToken,
) where
    R: FiringRepo,
    T: CurrentTasks,
    Z: OwnerZones,
    H: FiringHandler,
{
    loop {
        if shutdown.is_cancelled() {
            return;
        }
        let round = tokio::select! {
            biased;
            _ = shutdown.cancelled() => return,
            round = sweep.round(Utc::now()) => round,
        };
        let sleep = match round {
            // More may be due: go again at once.
            Ok(round) if round.full => continue,
            Ok(round) => round
                .next_wake
                .map(|at| (at - Utc::now()).to_std().unwrap_or_default())
                .map_or(POLL_INTERVAL, |until| until.min(POLL_INTERVAL)),
            Err(_) => POLL_INTERVAL,
        };
        tokio::select! {
            biased;
            _ = shutdown.cancelled() => return,
            _ = wake.notified() => {}
            _ = tokio::time::sleep(sleep) => {}
        }
    }
}
