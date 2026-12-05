//! Drain durable GitHub thread invalidations with independent bounded workers.

use std::{sync::Arc, time::Duration};

use github::domain::ports::GithubSyncService;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;

/// Each slot owns its claim and read; slow providers cannot block the other slots.
pub(crate) async fn run<S: GithubSyncService>(service: Arc<S>, cancellation: CancellationToken) {
    futures::future::join_all((0..4).map(|_| run_slot(service.clone(), cancellation.clone())))
        .await;
}

async fn run_slot<S: GithubSyncService>(service: Arc<S>, cancellation: CancellationToken) {
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => return,
            _ = interval.tick() => {}
        }
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => return,
            result = service.process_due_review_thread_refreshes() => {
                let _ = result.inspect_err(|_| {
                    tracing::warn!(error_kind = "review_thread_queue", "GitHub thread queue remains pending");
                });
            }
        }
    }
}
