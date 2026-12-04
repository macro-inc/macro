//! Drain durable GitHub thread invalidations with bounded shutdown.

use std::{sync::Arc, time::Duration};

use github::domain::ports::GithubSyncService;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;

/// Each process competes for fenced database claims; idle workers poll once per second.
pub(crate) async fn run<S: GithubSyncService>(service: Arc<S>, cancellation: CancellationToken) {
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
