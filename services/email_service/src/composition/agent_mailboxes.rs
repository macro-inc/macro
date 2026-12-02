//! Agent mailboxes: the service and its adapters.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use agent_credentials::AgentCreators;
use agent_credentials::rollout::PgAgentCreators;
use agent_mailbox::domain::models::MailCall;
use agent_mailbox::domain::ports::MailUsage;
use agent_mailbox::domain::service::AgentMailboxService;
use agent_mailbox::outbound::deadsimple::{ApiKey, DeadSimple};
use agent_mailbox::outbound::pg::{PgAgentDirectory, PgAgentMailboxRepository};
use agent_mailbox::outbound::rollout::CreatorRollout;
use anyhow::Context;
use feature_flags::outbound::posthog::PostHogFeatureFlags;
use macro_service_urls::DeadSimpleApiUrl;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use usage_ledger::domain::models::{EntityRef, EntityType, IdempotencyKey, NewUsage, Sku};
use usage_ledger::domain::ports::UsageLedger;
use usage_ledger::outbound::pg::PgUsageLedger;

use crate::config::Config;

pub(crate) type AgentMailboxSvc = AgentMailboxService<
    PgAgentMailboxRepository,
    DeadSimple,
    PgAgentDirectory,
    CreatorRollout<PgAgentCreators, PostHogFeatureFlags>,
>;

/// An agent's mailbox calls, recorded in the usage ledger as its creator's
/// usage on the teammate bill (`AgentCreators`: the agent's creator, or its
/// team's owner when that account is gone), kept per agent.
struct LedgerMailUsage {
    ledger: PgUsageLedger,
    creators: PgAgentCreators,
    directory: PgAgentDirectory,
}

/// The SKU each billed call is.
fn sku_of(call: MailCall) -> Sku {
    match call {
        MailCall::CreateInbox => Sku::MailInboxCreated,
        MailCall::Send => Sku::MailMessageSent,
        MailCall::Read => Sku::MailMessageRead,
    }
}

impl MailUsage for LedgerMailUsage {
    fn record<'a>(
        &'a self,
        agent: &'a MacroUserIdStr<'_>,
        call: MailCall,
        key: String,
    ) -> Pin<Box<dyn Future<Output = Result<(), rootcause::Report>> + Send + 'a>> {
        Box::pin(async move {
            let not_a_teammate =
                || rootcause::report!("a billed mail call of an account that is no agent teammate");
            let payer = self
                .creators
                .creator_of(agent)
                .await?
                .ok_or_else(not_a_teammate)?;
            let team_id = self
                .directory
                .team_of(agent)
                .await
                .map_err(|error| rootcause::Report::new(error).into_dynamic())?
                .ok_or_else(not_a_teammate)?;
            let usage = NewUsage {
                key: IdempotencyKey::new(&key).map_err(|error| rootcause::report!("{error}"))?,
                sku: sku_of(call),
                quantity: 1,
                occurred_at: chrono::Utc::now(),
                team_id: Some(team_id),
                user_id: payer,
                agent_user_id: Some(agent.clone().into_owned()),
                entity: EntityRef {
                    entity_type: EntityType::Mailbox,
                    entity_id: agent.as_ref().to_owned(),
                },
            };
            self.ledger
                .record(usage)
                .await
                .map(|_| ())
                .map_err(|error| rootcause::report!("{error}"))
        })
    }
}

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
        CreatorRollout::new(PgAgentCreators::new(db.clone()), flags),
        vendor_mode,
        Arc::new(LedgerMailUsage {
            ledger: PgUsageLedger::new(db.clone()),
            creators: PgAgentCreators::new(db.clone()),
            directory: PgAgentDirectory::new(db),
        }),
    ))
}
