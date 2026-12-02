//! Agent mailboxes: the service, mail arrivals, and their adapters.

use std::sync::Arc;
use std::time::Duration;

use agent_credentials::rollout::PgAgentCreators;
use agent_mailbox::domain::arrivals::MailArrivals;
use agent_mailbox::domain::models::{WalkOutcome, WalkRound};
use agent_mailbox::domain::service::AgentMailboxService;
use agent_mailbox::outbound::broker::BrokerMailEvents;
use agent_mailbox::outbound::computer_wake::ComputerWakes;
use agent_mailbox::outbound::deadsimple::{ApiKey, DeadSimple};
use agent_mailbox::outbound::pg::{PgAgentDirectory, PgAgentMailboxRepository};
use agent_mailbox::outbound::rollout::CreatorRollout;
use anyhow::Context;
use computer_wake_client::ComputerWakeClient;
use feature_flags::outbound::posthog::PostHogFeatureFlags;
use macro_service_urls::{AgentHarnessServiceUrl, DeadSimpleApiUrl};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::api::context::EmailEventBroker;
use crate::config::Config;

pub(crate) type AgentMailboxSvc = AgentMailboxService<
    PgAgentMailboxRepository,
    DeadSimple,
    PgAgentDirectory,
    CreatorRollout<PgAgentCreators, PostHogFeatureFlags>,
>;

pub(crate) type MailArrivalsSvc = MailArrivals<
    PgAgentMailboxRepository,
    DeadSimple,
    BrokerMailEvents<EmailEventBroker>,
    ComputerWakes,
>;

/// How often the relay looks for received mail to publish and wake for.
const RELAY_EVERY: Duration = Duration::from_secs(2);
/// How often the walker looks for mailboxes never walked into the index.
const WALK_EVERY: Duration = Duration::from_secs(30);
/// Most mailboxes one walker round walks.
const WALKS_PER_ROUND: u8 = 10;

/// The agent mailbox service over the configured provider key. An agent's
/// mailbox follows `enable-agent-teammates` for its creator; without a
/// PostHog key (`flags` is `None`) every agent's mailbox is off.
pub(crate) fn agent_mailboxes(
    config: &Config,
    db: sqlx::PgPool,
    flags: Option<PostHogFeatureFlags>,
) -> anyhow::Result<AgentMailboxSvc> {
    let api_key = ApiKey::new(config.deadsimple_api_key.as_ref().to_owned());

    let base_url = DeadSimpleApiUrl::new()?;
    let vendor_mode = DeadSimple::vendor_mode(base_url.as_str());
    tracing::info!(
        agent_mailbox.vendor_mode = ?vendor_mode,
        "agent mailboxes composed"
    );
    let provider = DeadSimple::new(base_url.as_str(), api_key)
        .context("could not build the deadsimple.email client")?;

    Ok(AgentMailboxService::new(
        PgAgentMailboxRepository::new(db.clone()),
        provider,
        PgAgentDirectory::new(db.clone()),
        CreatorRollout::new(PgAgentCreators::new(db), flags),
        vendor_mode,
    ))
}

/// Mail arrivals: the provider's webhook records mail, the relay publishes
/// `mail.received` and wakes the agent's computer.
pub(crate) fn mail_arrivals(
    config: &Config,
    db: sqlx::PgPool,
    broker: EmailEventBroker,
) -> anyhow::Result<MailArrivalsSvc> {
    let provider = DeadSimple::new(
        DeadSimpleApiUrl::new()?.as_str(),
        ApiKey::new(config.deadsimple_api_key.as_ref().to_owned()),
    )
    .context("could not build the deadsimple.email client")?;
    let wakes = ComputerWakeClient::new(
        &AgentHarnessServiceUrl::new()?,
        config.internal_api_key.as_ref(),
    )
    .context("could not build the computer wake client")?;

    Ok(MailArrivals::new(
        PgAgentMailboxRepository::new(db),
        provider,
        BrokerMailEvents::new(broker),
        ComputerWakes::new(wakes),
    ))
}

/// Relay received mail every [`RELAY_EVERY`] until `cancel`. A round opens
/// no span of its own (it runs every two seconds, mostly with nothing due);
/// each relayed message joins the trace of the delivery that noticed it, and
/// a failed round is logged.
pub(crate) fn spawn_relay(
    arrivals: Arc<MailArrivalsSvc>,
    tracker: &TaskTracker,
    cancel: CancellationToken,
) {
    tracker.spawn(async move {
        let mut relay = tokio::time::interval(RELAY_EVERY);
        relay.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = cancel.cancelled() => break,
                _ = relay.tick() => {
                    if let Err(error) = arrivals.relay().await {
                        tracing::warn!(error = ?error, "agent mail relay round failed");
                    }
                }
            }
        }
    });
}

/// Walk every mailbox never walked into the index, checking every
/// [`WALK_EVERY`] until `cancel`: a round walks due mailboxes one after
/// another (up to [`WALKS_PER_ROUND`]), each in a span of its own that logs
/// its failure, and stops at the first failure, which is retried after its
/// lease.
pub(crate) fn spawn_walker(
    mailboxes: Arc<AgentMailboxSvc>,
    tracker: &TaskTracker,
    cancel: CancellationToken,
) {
    tracker.spawn(async move {
        let mut walker = tokio::time::interval(WALK_EVERY);
        walker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = cancel.cancelled() => break,
                _ = walker.tick() => {
                    for _ in 0..WALKS_PER_ROUND {
                        match mailboxes.walk_next().await {
                            Ok(WalkRound::Walked(outcome)) if outcome != WalkOutcome::Failed => {}
                            Ok(WalkRound::Walked(_) | WalkRound::NothingDue) => break,
                            Err(error) => {
                                tracing::warn!(error = ?error, "could not claim an agent mailbox to walk");
                                break;
                            }
                        }
                    }
                }
            }
        }
    });
}
