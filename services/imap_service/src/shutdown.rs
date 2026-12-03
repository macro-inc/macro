//! Bound the combined HTTP and tracked-work drain below the ECS stop timeout.
use std::{future::Future, time::Duration};
use tokio_util::task::TaskTracker;

/// ECS allows 120 seconds after SIGTERM (`STOP_TIMEOUT_SECONDS` in
/// `infra/stacks/imap-service`). Keep fifteen for telemetry and exit. A
/// submission still in flight at the deadline was past its terminator fence,
/// or refused it during shutdown; the email worker replays a refused one.
pub(crate) const DRAIN_BUDGET: Duration = Duration::from_secs(105);

pub(crate) async fn drain(
    server: impl Future<Output = std::io::Result<()>>,
    tasks: &TaskTracker,
) -> Result<(), rootcause::Report> {
    // HTTP handlers can still be awaiting a tracked Submit. Apply one deadline
    // to both stages, rather than starting the clock after HTTP has drained.
    tokio::time::timeout(DRAIN_BUDGET, async {
        let result = server.await;
        tasks.wait().await;
        result
    })
    .await
    .inspect_err(|_| {
        tracing::warn!(
            remaining_tasks = tasks.len(),
            "IMAP shutdown drain deadline expired"
        );
    })??;
    Ok(())
}

#[cfg(test)]
mod test;
