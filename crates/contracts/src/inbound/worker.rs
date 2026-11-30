//! The background loop: packets that are due, queued mail, and documents
//! nothing kept. Every replica runs it; each round claims its work in the
//! database, so replicas take disjoint items.

use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::domain::service::{ContractsService, UpkeepReport};

/// How often a quiet worker looks for work.
const ROUND_INTERVAL: Duration = Duration::from_secs(60);
/// Items one round takes of each kind.
const BATCH: u32 = 50;

/// Run upkeep until `stop` is cancelled. A round that is under way finishes
/// first: what it claimed has already been counted against its retries.
pub fn run(
    service: Arc<ContractsService>,
    stop: CancellationToken,
) -> impl Future<Output = ()> + Send {
    worker_loop(service, stop)
}

async fn worker_loop(service: Arc<ContractsService>, stop: CancellationToken) {
    loop {
        let busy = round(&service).await;
        if busy {
            // A full batch means more is waiting; go straight to the next one
            // unless asked to stop.
            if stop.is_cancelled() {
                return;
            }
            continue;
        }
        tokio::select! {
            biased;
            () = stop.cancelled() => return,
            () = service.mail_queued() => {}
            () = tokio::time::sleep(ROUND_INTERVAL) => {}
        }
    }
}

/// One round of each kind of upkeep. Returns whether any kind filled its
/// batch.
async fn round(service: &ContractsService) -> bool {
    let due = service.run_due(BATCH).await;
    let mail = service.deliver_mail(BATCH).await;
    let documents = service.clean_documents(BATCH).await;

    [due, mail, documents]
        .into_iter()
        .any(|outcome| match outcome {
            Ok(report) => filled(&report),
            Err(error) => {
                tracing::warn!(?error, "contracts upkeep round failed");
                false
            }
        })
}

/// Whether a round took a whole batch and finished at least one item. A
/// batch in which everything failed is not retried at once.
fn filled(report: &UpkeepReport) -> bool {
    report.claimed >= BATCH && report.done > 0
}
