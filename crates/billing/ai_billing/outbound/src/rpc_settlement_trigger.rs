//! Asks the authentication service (which owns Stripe) to settle a payer.

#[cfg(test)]
mod test;

use ai_billing_core::SettlementTrigger;
use authentication_service_rpc::AiBilling;
use authentication_service_rpc::client::AuthRpcClient;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
use std::time::Duration;

/// Pauses between attempts; the last entry is the number of attempts.
const RETRY_BACKOFF: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(5)];

/// [`SettlementTrigger`] over the authentication service's [`AiBilling`]
/// API. Runs on a background task with a short bounded retry. Settlement is
/// idempotent and is requested again by the payer's next completion, by
/// every Billing page view (the summary endpoint settles first), and by the
/// authentication service's own reconciliation sweep, which settles everyone
/// with recent counted usage on a schedule; a request that still fails after
/// the retries is picked up there rather than queued durably.
pub struct RpcSettlementTrigger<Billing = AuthRpcClient> {
    billing: Arc<Billing>,
}

impl<Billing> Clone for RpcSettlementTrigger<Billing> {
    fn clone(&self) -> Self {
        Self {
            billing: Arc::clone(&self.billing),
        }
    }
}

impl<Billing: AiBilling> RpcSettlementTrigger<Billing> {
    /// Settle through `billing`.
    pub fn new(billing: Billing) -> Self {
        Self {
            billing: Arc::new(billing),
        }
    }
}

impl<Billing: AiBilling> SettlementTrigger for RpcSettlementTrigger<Billing> {
    fn request_settlement(&self, payer: MacroUserIdStr<'static>) {
        let billing = Arc::clone(&self.billing);
        tokio::spawn(async move {
            let mut backoff = RETRY_BACKOFF.iter();
            loop {
                let Err(e) = billing.settle(payer.clone()).await else {
                    return;
                };
                match backoff.next() {
                    Some(pause) => {
                        tracing::warn!(error = ?e, "ai billing settlement request failed; retrying");
                        tokio::time::sleep(*pause).await;
                    }
                    None => {
                        tracing::error!(
                            error = ?e,
                            attempts = RETRY_BACKOFF.len() + 1,
                            "ai billing settlement request failed; the next completion, billing page view, or reconciliation sweep retries"
                        );
                        return;
                    }
                }
            }
        });
    }
}
