//! Tells managed people about account manager approvals, claims and first
//! uses, within a few seconds of the event being recorded.

use std::{sync::Arc, time::Duration};

use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;

use crate::api::context::AccountManagerServiceType;

/// Most passes find nothing to send.
const NOTICE_INTERVAL: Duration = Duration::from_secs(5);

/// Send pending notices until shutdown; each pass is its own
/// `account_manager.send_notices` span.
pub(crate) async fn run(service: Arc<AccountManagerServiceType>, cancellation: CancellationToken) {
    let mut interval = tokio::time::interval(NOTICE_INTERVAL);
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
            result = service.send_notices() => {
                let _ = result.inspect_err(|error| {
                    tracing::warn!(error = ?error, "account manager notices failed");
                });
            }
        }
    }
}
