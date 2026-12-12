//! Credential requests: an agent asks the people in a channel for a credential,
//! and a team member answers on the request's card with a vault item. A
//! person who may manage the item grants the agent at once (an Agent View
//! grant with standing approval); the agent's responsible human, who cannot,
//! opens the ordinary reviewed request on the item instead. Either way the
//! value stays in the vault: the agent then uses the item through its routes.
//! Need, host and purpose are the agent's untrusted text and never reach logs
//! or traces.
use super::{AgentCall, AgentVaultService, REQUEST_LIMITS, admits};
use crate::{
    agent::{
        AgentAction, AgentError, AgentPolicy, StoredRequestStatus,
        credential_request::{
            AgentCredentialRequestState, AgentRequestKind, AnswerCredentialRequest,
            CredentialRequestBody, CredentialRequestItem, CredentialRequestStatus,
            CredentialRequestView, REQUEST_LIFETIME, Settlement, StoredCredentialRequest,
        },
        ports::*,
    },
    models::{Actor, Error, ItemId, ItemQuery, Permission, TeamId, VaultChange},
};
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument as _;
use uuid::Uuid;

/// Whether asking created a request or found the open one.
pub enum CredentialRequested {
    /// Newly created.
    Created(AgentCredentialRequestState),
    /// The open request for the same channel, need and host.
    Existing(AgentCredentialRequestState),
}

impl AgentVaultService {
    /// Ask the people in a channel for a credential. The agent must be in the
    /// channel, and so must everyone it names; by default it asks its
    /// responsible human. An open, unexpired request for the same channel,
    /// need and host is returned instead of a new one.
    #[tracing::instrument(skip_all, err, name = "passwords.agent.credential_request.create", fields(team_id = %call.team.0, request_id = tracing::field::Empty, outcome = tracing::field::Empty))]
    pub async fn request_credential(
        &self,
        call: AgentCall,
        body: Result<CredentialRequestBody, AgentError>,
    ) -> Result<CredentialRequested, AgentError> {
        Self::bounded(async {
            let (agent, directory) = self.admit_agent(&call).await?;
            let body = body?.validate()?;
            let named = body.addressed_to.is_some();
            let addressed_to = body
                .addressed_to
                .unwrap_or_else(|| vec![directory.owner_user_id.clone()]);
            let mut asked = vec![agent.agent_user_id.clone()];
            if named {
                asked.extend(addressed_to.iter().cloned());
            }
            let present = self.channels.participants(body.channel, &asked).await?;
            let is_present = |user: &MacroUserIdStr<'_>| {
                present.iter().any(|seen| seen.as_ref() == user.as_ref())
            };
            // A channel the agent is not in does not exist for it.
            if !is_present(&agent.agent_user_id) {
                tracing::Span::current().record("outcome", "not_in_channel");
                return Err(AgentError::NotFound);
            }
            // Nor does another team's channel: its people answer from another vault.
            if self
                .channels
                .team(body.channel)
                .await?
                .is_some_and(|team| team != agent.team)
            {
                tracing::Span::current().record("outcome", "other_team_channel");
                return Err(AgentError::NotFound);
            }
            if named && !addressed_to.iter().all(is_present) {
                tracing::Span::current().record("outcome", "addressee_not_in_channel");
                return Err(AgentError::Invalid);
            }
            let now = (self.clock)();
            let opened = self
                .requests
                .open_credential_request(NewCredentialRequest {
                    id: Uuid::now_v7(),
                    team: agent.team,
                    agent: agent.agent_user_id.clone(),
                    channel: body.channel,
                    need: body.need,
                    host: body.host,
                    purpose: body.purpose,
                    addressed_to,
                    wake: agent.attribution,
                    expires_at: now + REQUEST_LIFETIME,
                    limits: REQUEST_LIMITS,
                })
                .await?;
            let (stored, created) = match opened {
                CredentialRequestOpened::Created(stored) => (stored, true),
                CredentialRequestOpened::Existing(stored) => (stored, false),
                CredentialRequestOpened::RetryAt(at) => {
                    tracing::Span::current().record("outcome", "rate_limited");
                    return Err(self.retry_after(at));
                }
            };
            let span = tracing::Span::current();
            span.record("request_id", tracing::field::display(stored.id));
            span.record("outcome", if created { "created" } else { "existing" });
            let state = self.agent_state(&stored).await?;
            Ok(if created {
                CredentialRequested::Created(state)
            } else {
                CredentialRequested::Existing(state)
            })
        })
        .await
    }

    /// The agent's own credential request; any other is `not_found`.
    #[tracing::instrument(skip_all, err, name = "passwords.agent.credential_request.state", fields(team_id = %call.team.0, request_id = %request, viewer = "agent", status = tracing::field::Empty))]
    pub async fn credential_request_state(
        &self,
        call: AgentCall,
        request: Uuid,
    ) -> Result<AgentCredentialRequestState, AgentError> {
        Self::bounded(async {
            let agent = self.admit(&call).await?;
            let stored = self
                .requests
                .credential_request(agent.team, request)
                .await?
                .filter(|stored| stored.agent.as_ref() == agent.agent_user_id.as_ref())
                .ok_or(AgentError::NotFound)?;
            let state = self.agent_state(&stored).await?;
            tracing::Span::current().record("status", state.status.as_str());
            Ok(state)
        })
        .await
    }

    /// A credential request as a team member sees it on its card.
    #[tracing::instrument(skip_all, err, name = "passwords.agent.credential_request.state", fields(team_id = %team.0, request_id = %request, viewer = "member", status = tracing::field::Empty))]
    pub async fn credential_request_view(
        &self,
        actor: &Actor,
        team: TeamId,
        request: Uuid,
    ) -> Result<CredentialRequestView, AgentError> {
        let admin = self.reviewer(actor, team).await?;
        let stored = self.member_request(actor, team, request).await?;
        let view = self.view(actor, admin, &stored).await?;
        tracing::Span::current().record("status", view.status.as_str());
        Ok(view)
    }

    /// Answer an open request with an item. Under the item's vault lock: a
    /// person who may manage it (its creator or a team administrator) grants
    /// the agent View with standing approval and the card is answered; the
    /// agent's responsible human otherwise opens a reviewed request for the
    /// agent and the card awaits review; anyone else is refused. Answering
    /// again with the same item returns the card; another item conflicts.
    #[tracing::instrument(skip_all, err, name = "passwords.agent.credential_request.answer", fields(team_id = %team.0, request_id = %request, item_id = tracing::field::Empty, outcome = tracing::field::Empty))]
    pub async fn answer_credential_request(
        &self,
        actor: &Actor,
        team: TeamId,
        request: Uuid,
        body: Result<AnswerCredentialRequest, AgentError>,
    ) -> Result<CredentialRequestView, AgentError> {
        let admin = self.reviewer(actor, team).await?;
        let body = body?;
        let item = body.item_id;
        tracing::Span::current().record("item_id", tracing::field::display(item.0));
        self.member_request(actor, team, request).await?;
        let _lock = self.vault.repository.lock(team, item).await?;
        // Read again under the lease: another answer may have settled it.
        let stored = self.member_request(actor, team, request).await?;
        match stored.status_at((self.clock)()) {
            CredentialRequestStatus::Open => {}
            CredentialRequestStatus::Answered | CredentialRequestStatus::PendingReview
                if stored.item == Some(item) =>
            {
                tracing::Span::current().record("outcome", "replayed");
                return self.view(actor, admin, &stored).await;
            }
            _ => {
                tracing::Span::current().record("outcome", "settled");
                return Err(AgentError::Conflict);
            }
        }
        // The item must be one this person can see; it is then a live item of
        // the request's team.
        let mut record = self.vault.access(actor, team, item, false).await?;
        let agent = stored.agent.clone();
        let directory = self
            .directory
            .resolve(&agent)
            .await
            .map_err(|_| AgentError::Unavailable)?
            .filter(|directory| directory.agent_user_id.as_ref() == agent.as_ref());
        let Some(directory) = directory.filter(|directory| admits(directory, team)) else {
            tracing::Span::current().record("outcome", "agent_not_admitted");
            return Err(AgentError::InvalidAgent);
        };
        let row = self
            .agents
            .access(team, &[item], &agent)
            .await?
            .into_iter()
            .next()
            .map(|(_, row)| row);
        let policy = AgentPolicy::of(&record, &agent, row.as_ref());
        let card = |settlement| CardSettlement {
            team,
            request,
            channel: stored.channel,
            settlement,
            item: Some(item),
            answered_by: actor.user_id.clone(),
        };
        let manages = admin
            || record.user_id.as_ref() == actor.user_id.as_ref()
            || self.vault.owns_creator_agent(actor, team, &record).await?;
        let responsible = directory.owner_user_id.as_ref() == actor.user_id.as_ref();
        if !manages && !responsible {
            tracing::Span::current().record("outcome", "forbidden");
            return Err(AgentError::Forbidden);
        }
        // Already usable: nothing to grant or ask.
        if policy.require_use().is_ok() {
            let settled = self
                .requests
                .settle_credential_request(&card(Settlement::Answered))
                .await?;
            tracing::Span::current().record("outcome", "already_usable");
            return self.view(actor, admin, &settled).await;
        }
        if manages {
            // Keep a grant the agent already holds; otherwise View.
            let permission = policy.grant.unwrap_or(Permission::View);
            Self::set_agent_grant(&mut record, &agent, Some(permission));
            let pending = row
                .as_ref()
                .and_then(|row| row.request.as_ref())
                .filter(|pending| pending.status == StoredRequestStatus::Pending);
            let (expected, request_status) = match pending {
                Some(pending) => (
                    Expected::Request {
                        id: pending.id,
                        revision: pending.revision,
                    },
                    Some(StoredRequestStatus::Approved),
                ),
                None => (
                    Expected::PermissionRevision(
                        row.as_ref().map_or(0, |row| row.permission_revision),
                    ),
                    None,
                ),
            };
            self.agents
                .transition(AccessTransition {
                    record,
                    agent,
                    approved: true,
                    expected,
                    request_status,
                    permission_changed: true,
                    reviewer: actor.user_id.clone(),
                    action: AgentAction::AgentAccessApprove,
                    card: Some(card(Settlement::Answered)),
                })
                .await?;
            self.vault.changes.publish(VaultChange::AgentAccess {
                team,
                item,
                request: pending.map(|pending| pending.id),
            });
            tracing::Span::current().record("outcome", "answered");
        } else {
            let human_creator = if record.user_id.as_ref() != agent.as_ref()
                && self.vault.repository.is_human(&record.user_id).await?
            {
                Some(record.user_id.clone())
            } else {
                self.vault
                    .repository
                    .agent_owner(team, &record.user_id)
                    .await?
            };
            let outcome = self
                .agents
                .request(NewRequest {
                    team,
                    item,
                    agent,
                    wake: stored.wake,
                    permission: Permission::View,
                    human_creator,
                    request_id: Uuid::now_v7(),
                    item_name: record.metadata.name.clone(),
                    limits: REQUEST_LIMITS,
                    card: Some(card(Settlement::PendingReview)),
                })
                .await?;
            let access_request = match outcome {
                RequestOutcome::RetryAt(at) => {
                    tracing::Span::current().record("outcome", "rate_limited");
                    return Err(self.retry_after(at));
                }
                _ => self
                    .requests
                    .credential_request(team, request)
                    .await?
                    .and_then(|settled| settled.access_request),
            };
            self.vault.changes.publish(VaultChange::AgentAccess {
                team,
                item,
                request: access_request,
            });
            tracing::Span::current().record("outcome", "pending_review");
        }
        let settled = self.member_request(actor, team, request).await?;
        self.view(actor, admin, &settled).await
    }

    /// Decline an open request. Declining a declined request returns it.
    #[tracing::instrument(skip_all, err, name = "passwords.agent.credential_request.decline", fields(team_id = %team.0, request_id = %request, outcome = tracing::field::Empty))]
    pub async fn decline_credential_request(
        &self,
        actor: &Actor,
        team: TeamId,
        request: Uuid,
    ) -> Result<CredentialRequestView, AgentError> {
        let admin = self.reviewer(actor, team).await?;
        let stored = self.member_request(actor, team, request).await?;
        match stored.status_at((self.clock)()) {
            CredentialRequestStatus::Open => {}
            CredentialRequestStatus::Declined => {
                tracing::Span::current().record("outcome", "replayed");
                return self.view(actor, admin, &stored).await;
            }
            _ => {
                tracing::Span::current().record("outcome", "settled");
                return Err(AgentError::Conflict);
            }
        }
        let settled = self
            .requests
            .settle_credential_request(&CardSettlement {
                team,
                request,
                channel: stored.channel,
                settlement: Settlement::Declined,
                item: None,
                answered_by: actor.user_id.clone(),
            })
            .await?;
        tracing::Span::current().record("outcome", "declined");
        self.view(actor, admin, &settled).await
    }

    /// Deliver committed credential request events: `created` announces the
    /// ask in its channel, `answered` hints the agent. Not gated by rollout,
    /// like the other vault jobs. Failures are deferred with backoff.
    #[tracing::instrument(skip_all, err, name = "passwords.agent.credential_request.deliver", fields(delivered = tracing::field::Empty, failed = tracing::field::Empty))]
    pub async fn deliver_credential_request_events(&self) -> Result<usize, AgentError> {
        let mut delivered = 0;
        let mut failed = 0;
        for event in self
            .requests
            .undelivered_credential_request_events()
            .await?
        {
            // Each delivery joins the trace of the request that enqueued it.
            let span = tracing::info_span!(
                "passwords.agent.credential_request.deliver_one",
                event_id = %event.id,
                request_id = %event.request.id,
            );
            crate::trace_context::adopt(&span, event.traceparent.as_deref());
            let delivered_one = self
                .events
                .deliver_credential_request(&event)
                .instrument(span)
                .await;
            match delivered_one {
                Ok(()) => {
                    self.requests
                        .credential_request_event_delivered(event.id)
                        .await?;
                    delivered += 1;
                }
                Err(error) => {
                    failed += 1;
                    self.requests
                        .defer_credential_request_event(event.id)
                        .await?;
                    tracing::warn!(event_id = %event.id, request_id = %event.request.id, error = %error, "passwords credential request event delivery failed; retained for retry");
                }
            }
        }
        tracing::Span::current().record("delivered", delivered);
        tracing::Span::current().record("failed", failed);
        Ok(delivered)
    }

    /// A request of the team, for a member who passed admission and is a
    /// current participant of its channel; anyone else learns nothing of it.
    async fn member_request(
        &self,
        actor: &Actor,
        team: TeamId,
        request: Uuid,
    ) -> Result<StoredCredentialRequest, AgentError> {
        let stored = self
            .requests
            .credential_request(team, request)
            .await?
            .ok_or(AgentError::NotFound)?;
        let present = self
            .channels
            .participants(stored.channel, std::slice::from_ref(&actor.user_id))
            .await?;
        if !present
            .iter()
            .any(|user| user.as_ref() == actor.user_id.as_ref())
        {
            return Err(AgentError::NotFound);
        }
        Ok(stored)
    }

    /// The card as `actor` sees it: `can_answer` while it is open and they
    /// could answer it, as a team administrator, the agent's responsible
    /// human, or the creator of an item they could answer with.
    async fn view(
        &self,
        actor: &Actor,
        admin: bool,
        stored: &StoredCredentialRequest,
    ) -> Result<CredentialRequestView, AgentError> {
        let status = stored.status_at((self.clock)());
        let can_answer = status == CredentialRequestStatus::Open
            && (admin
                || self.responsible(actor, stored).await?
                || self.manages_any(actor, stored.team).await?);
        Ok(CredentialRequestView {
            request_id: stored.id,
            kind: AgentRequestKind::Credential,
            need: stored.need,
            host: stored.host.clone(),
            purpose: stored.purpose.clone(),
            agent_user_id: stored.agent.clone(),
            channel_id: stored.channel,
            status,
            answered_by: stored.answered_by.clone(),
            answered_at: stored.answered_at,
            expires_at: stored.expires_at,
            item_id: stored.item,
            can_answer,
        })
    }

    /// Whether `actor` is the responsible human of the request's agent.
    async fn responsible(
        &self,
        actor: &Actor,
        stored: &StoredCredentialRequest,
    ) -> Result<bool, AgentError> {
        Ok(self
            .directory
            .resolve(&stored.agent)
            .await
            .map_err(|_| AgentError::Unavailable)?
            .is_some_and(|directory| {
                directory.agent_user_id.as_ref() == stored.agent.as_ref()
                    && directory.owner_user_id.as_ref() == actor.user_id.as_ref()
            }))
    }

    /// Whether `actor` created any live item of the team: one they could answer with.
    async fn manages_any(&self, actor: &Actor, team: TeamId) -> Result<bool, AgentError> {
        let page = self
            .vault
            .list_page(
                actor,
                team,
                ItemQuery {
                    search: String::new(),
                    kinds: vec![],
                    folder: None,
                    favorites_only: false,
                    managed_only: true,
                    limit: 1,
                    cursor: None,
                },
            )
            .await?;
        Ok(!page.items.is_empty())
    }

    async fn agent_state(
        &self,
        stored: &StoredCredentialRequest,
    ) -> Result<AgentCredentialRequestState, AgentError> {
        let status = stored.status_at((self.clock)());
        // The item is the agent's to use only once the answer stands.
        let item = match (status, stored.item) {
            (CredentialRequestStatus::Answered, Some(item)) => {
                self.live_item(stored.team, item).await?
            }
            _ => None,
        };
        Ok(AgentCredentialRequestState {
            request_id: stored.id,
            status,
            item,
            expires_at: stored.expires_at,
        })
    }

    /// The answered item while it is a live item of the team.
    async fn live_item(
        &self,
        team: TeamId,
        item: ItemId,
    ) -> Result<Option<CredentialRequestItem>, AgentError> {
        match self.vault.repository.get(team, item).await {
            Ok(record) if !record.deleting && record.metadata.team_id == team => {
                Ok(Some(CredentialRequestItem {
                    team_id: team,
                    item_id: item,
                    kind: record.metadata.kind,
                    version: record.metadata.version,
                }))
            }
            Ok(_) | Err(Error::NotFound) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn retry_after(&self, at: chrono::DateTime<chrono::Utc>) -> AgentError {
        let wait = at.signed_duration_since((self.clock)());
        AgentError::RateLimited {
            retry_after_ms: u64::try_from(wait.num_milliseconds())
                .unwrap_or(0)
                .saturating_add(1),
        }
    }
}
