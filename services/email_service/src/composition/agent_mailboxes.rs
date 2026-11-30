//! Agent mailboxes: the service and its adapters.

use agent_mailbox::domain::service::AgentMailboxService;
use agent_mailbox::outbound::deadsimple::{ApiKey, DeadSimple};
use agent_mailbox::outbound::pg::{PgAgentDirectory, PgAgentMailboxRepository};
use anyhow::Context;
use macro_service_urls::DeadSimpleApiUrl;

use crate::config::Config;

pub(crate) type AgentMailboxSvc =
    AgentMailboxService<PgAgentMailboxRepository, DeadSimple, PgAgentDirectory>;

/// The agent mailbox service. Without a provider key it answers
/// `not_configured`.
pub(crate) fn agent_mailboxes(
    config: &Config,
    db: sqlx::PgPool,
) -> anyhow::Result<AgentMailboxSvc> {
    let api_key = config
        .deadsimple_api_key()
        .map(|key| ApiKey::new(key.to_owned()));

    let base_url = DeadSimpleApiUrl::new()?;
    let vendor_mode = DeadSimple::vendor_mode(base_url.as_str());
    tracing::info!(
        agent_mailbox.configured = api_key.is_some(),
        agent_mailbox.vendor_mode = ?vendor_mode,
        "agent mailboxes composed"
    );
    let provider = DeadSimple::new(base_url.as_str(), api_key)
        .context("could not build the deadsimple.email client")?;

    Ok(AgentMailboxService::new(
        PgAgentMailboxRepository::new(db.clone()),
        provider,
        PgAgentDirectory::new(db),
        vendor_mode,
    ))
}
