//! The runtime's credential fetch: one field of an item the agent may use, for
//! injection into https requests to the item's pinned hosts. Authority is the
//! clipboard rule, `G && (C || A)`: an item the agent created needs no review,
//! another item the existing reviewed grant. The hosts are pinned without
//! review, when the agent stores the item or on its first fetch.
use super::{AgentCall, AgentVaultService};
use crate::domain::agent::{
    AdmittedAgent, AgentAction, AgentError, AgentKind, CredentialAttribution, Slot,
    credential::{CredentialFetch, FetchedCredential},
    ports::{AgentAudit, FetchAdmission, FetchLimits},
};
use crate::domain::models::ItemId;
use chrono::TimeDelta;
use uuid::Uuid;

/// Fetches allowed per agent and item. The runtime caches a value for at most
/// 60 seconds, so steady use is about 60 an hour.
pub const FETCH_LIMITS: FetchLimits = FetchLimits {
    max_fetches: 120,
    window: TimeDelta::hours(1),
};

impl AgentVaultService {
    /// Fetch one field of a usable login or API item and its pinned use.
    /// Admission: directory lookup, rollout, directory admission, a wake or
    /// run id, provider presence; then
    /// current use authority, rechecked after the provider read. An item
    /// without a pinned use takes the one the fetch supplies (first bind).
    /// Every fetch is audited, within its own rate limit.
    #[tracing::instrument(skip_all, err, name = "passwords.agent.credential", fields(team_id = %call.team.0, item_id = %item.0, attribution = tracing::field::Empty, version = tracing::field::Empty, first_bind = tracing::field::Empty, outcome = tracing::field::Empty))]
    pub async fn fetch_credential(
        &self,
        call: AgentCall,
        item: ItemId,
        body: Result<CredentialFetch, AgentError>,
    ) -> Result<FetchedCredential, AgentError> {
        Self::bounded(async {
            let agent = self.admit_credential(&call).await?;
            let body = body?;
            let supplied = body
                .credential_use
                .map(super::super::credential::CredentialUse::validated)
                .transpose()?;
            let team = agent.team;
            let _lock = self.vault.repository.lock(team, item).await?;
            self.load(&agent, item).await?.1.require_use()?;
            self.vault.reconcile(team, item).await?;
            let (mut record, policy) = self.load(&agent, item).await?;
            policy.require_use()?;
            if AgentKind::of(&record.metadata.kind)? != body.field.kind() {
                return Err(AgentError::Invalid);
            }

            // The pinned use is fixed for agents. Without one, this fetch pins
            // the use it supplies, as an ordinary metadata save under the lease.
            let credential_use = match (record.credential_use.clone(), supplied) {
                (Some(pinned), Some(supplied)) if pinned != supplied => {
                    tracing::Span::current().record("outcome", "use_mismatch");
                    return Err(AgentError::Forbidden);
                }
                (Some(pinned), _) => pinned,
                (None, Some(supplied)) => {
                    tracing::Span::current().record("first_bind", true);
                    record.credential_use = Some(supplied.clone());
                    self.vault
                        .repository
                        .save(&record, Some(record.metadata.version))
                        .await?;
                    record = self.load(&agent, item).await?.0;
                    supplied
                }
                (None, None) => return Err(AgentError::CredentialUseRequired),
            };
            let version = record.metadata.version;
            tracing::Span::current().record("version", version);

            let (wake, run) = match agent.attribution {
                CredentialAttribution::Wake(wake) => (Some(wake), None),
                CredentialAttribution::Run(run) => (None, Some(run)),
            };
            let admission = self
                .agents
                .record_credential_fetch(
                    &AgentAudit {
                        team,
                        item,
                        actor: agent.agent_user_id.clone(),
                        agent: agent.agent_user_id.clone(),
                        wake,
                        run,
                        action: AgentAction::AgentCredentialFetch,
                        permission_revision: Some(policy.permission_revision),
                        item_version: Some(version),
                        event_id: Uuid::now_v7(),
                    },
                    FETCH_LIMITS,
                )
                .await?;
            if let FetchAdmission::RetryAt(at) = admission {
                tracing::Span::current().record("outcome", "rate_limited");
                let wait = at.signed_duration_since((self.clock)());
                let retry_after_ms = u64::try_from(wait.num_milliseconds())
                    .unwrap_or(0)
                    .saturating_add(1);
                return Err(AgentError::RateLimited { retry_after_ms });
            }

            let values = self.vault.provider.read(team, item, version).await?;
            self.recheck_with(&agent, &record, |policy| policy.require_use().map(drop))
                .await
                .inspect_err(|_| {
                    tracing::Span::current().record("outcome", "post_io_denied");
                })?;
            let value = match body.field.slot() {
                Slot::Username => values.username.clone(),
                Slot::Password => values.password.clone(),
            };
            if value.0.is_empty() {
                return Err(AgentError::FieldNotSet);
            }
            tracing::Span::current().record("outcome", "fetched");
            Ok(FetchedCredential {
                value,
                version,
                credential_use,
            })
        })
        .await
    }

    /// The shared admission steps, then exactly one of a wake or a run id,
    /// then provider presence.
    async fn admit_credential(
        &self,
        call: &AgentCall,
    ) -> Result<AdmittedAgent<CredentialAttribution>, AgentError> {
        self.admit_principal(call).await?;
        let attribution = match (call.wake.as_deref(), call.run.as_deref()) {
            (Some(wake), None) => CredentialAttribution::Wake(self.wake(Some(wake))?),
            (None, Some(run)) => CredentialAttribution::Run(self.run(Some(run))?),
            _ => return Err(AgentError::InvalidSessionAttribution),
        };
        tracing::Span::current().record(
            "attribution",
            match attribution {
                CredentialAttribution::Wake(_) => "wake",
                CredentialAttribution::Run(_) => "run",
            },
        );
        if !self.availability.provider_configured() {
            return Err(AgentError::Unavailable);
        }
        Ok(AdmittedAgent {
            agent_user_id: call.key_user.clone(),
            team: call.team,
            attribution,
        })
    }
}
