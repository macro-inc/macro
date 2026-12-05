//! Delivery of committed agent approval events: request cards appear in their
//! channel, and answers wake the agent, within a couple of seconds.

use agent_approvals::domain::service::AgentApprovalService;
use std::{sync::Arc, time::Duration};
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;

/// Most passes find nothing due.
const DELIVERY_INTERVAL: Duration = Duration::from_secs(2);

/// Deliver committed approval events until shutdown; each pass is its own
/// `agent_approvals.deliver` span.
pub(crate) async fn run(service: Arc<AgentApprovalService>, cancellation: CancellationToken) {
    let mut interval = tokio::time::interval(DELIVERY_INTERVAL);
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
            result = service.deliver_events() => {
                let _ = result.inspect_err(|error| {
                    tracing::warn!(error = ?error, "agent approval event delivery failed");
                });
            }
        }
    }
}
