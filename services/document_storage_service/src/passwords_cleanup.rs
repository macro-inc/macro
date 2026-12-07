//! Cancellation-aware scheduling for explicit item deletion, retained TOTP
//! cleanup, committed agent access-request and credential-request event
//! delivery and unfinished team vault setups.

use std::{sync::Arc, time::Duration};
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;
use {passwords_core::agent::service::AgentVaultService, passwords_core::service::PasswordService};

const CLEANUP_INTERVAL: Duration = Duration::from_secs(60);
/// Setups that a write started and could not finish wait for this pass; their
/// rows carry their own backoff, so most passes find nothing due.
const VAULT_SETUP_INTERVAL: Duration = Duration::from_secs(5);
/// Backfill passes run every sixth resume pass: about every 30 s, so a new
/// team's vault is requested within half a minute of its creation.
const BACKFILL_EVERY_PASSES: u64 = 6;

/// Run immediate and periodic cleanup until the service begins shutdown.
pub(crate) async fn run(
    service: Arc<PasswordService>,
    agents: Arc<AgentVaultService>,
    cancellation: CancellationToken,
) {
    let mut interval = tokio::time::interval(CLEANUP_INTERVAL);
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
            result = async {
                service.cleanup_retired_items().await?;
                service.cleanup_expired_totp_enrollments().await
            } => {
                // The domain emits per-item and enrollment spans and retains unsuccessful
                // work in the journal for the next pass. Never log vault data.
                let _ = result.inspect_err(|error| {
                    tracing::warn!(error = ?error, "passwords vault cleanup failed");
                });
            }
        }

        tokio::select! {
            biased;
            _ = cancellation.cancelled() => return,
            result = agents.deliver_access_events() => {
                let _ = result.inspect_err(|error| {
                    tracing::warn!(error = ?error, "passwords agent access event delivery failed");
                });
            }
        }
    }
}

/// Credential request cards appear in their channel and answers reach the
/// agent within a couple of seconds; most passes find nothing due.
const CREDENTIAL_REQUEST_INTERVAL: Duration = Duration::from_secs(2);

/// Deliver committed credential request events until shutdown.
pub(crate) async fn deliver_credential_requests(
    agents: Arc<AgentVaultService>,
    cancellation: CancellationToken,
) {
    let mut interval = tokio::time::interval(CREDENTIAL_REQUEST_INTERVAL);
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
            result = agents.deliver_credential_request_events() => {
                let _ = result.inspect_err(|error| {
                    tracing::warn!(error = ?error, "passwords credential request event delivery failed");
                });
            }
        }
    }
}

/// Request setup for every team without a vault and finish the setups that
/// passes and writes started, until shutdown. Without a provisioner nothing
/// is requested or found.
pub(crate) async fn resume_vault_setup(
    service: Arc<PasswordService>,
    cancellation: CancellationToken,
) {
    let mut interval = tokio::time::interval(VAULT_SETUP_INTERVAL);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut pass: u64 = 0;
    loop {
        pass = pass.wrapping_add(1);
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => return,
            _ = interval.tick() => {}
        }
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => return,
            result = async {
                // Every few passes, request setup for teams that have none,
                // which this and the following passes then set up.
                if pass % BACKFILL_EVERY_PASSES == 1 {
                    service.request_missing_vault_setups().await?;
                }
                service.resume_vault_setup().await
            } => {
                let _ = result.inspect_err(|error| {
                    tracing::warn!(error = ?error, "passwords vault setup resume failed");
                });
            }
        }
    }
}
