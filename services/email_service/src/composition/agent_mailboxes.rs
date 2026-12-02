//! Agent mailboxes: the service and its adapters.

use agent_credentials::rollout::PgAgentCreators;
use agent_mailbox::domain::service::AgentMailboxService;
use agent_mailbox::outbound::deadsimple::{ApiKey, DeadSimple};
use agent_mailbox::outbound::pg::{PgAgentDirectory, PgAgentMailboxRepository};
use agent_mailbox::outbound::rollout::CreatorRollout;
use anyhow::Context;
use dead_simple_api_url::DeadSimpleApiUrl;
use feature_flags::outbound::posthog::PostHogFeatureFlags;

use crate::config::Config;

pub(crate) type AgentMailboxSvc = AgentMailboxService<
    PgAgentMailboxRepository,
    DeadSimple,
    PgAgentDirectory,
    CreatorRollout<PgAgentCreators, PostHogFeatureFlags>,
>;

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
