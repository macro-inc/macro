//! Approval use cases. An admitted agent teammate asks the people in a channel
//! it is in to approve one dangerous action; an addressed person approves or
//! declines on the request's card; the agent spends an approval once, for the
//! danger it was asked for, right before acting. The purpose is the agent's
//! untrusted text and never reaches logs or traces.
use super::{
    models::{
        AgentApprovalState, Answer, ApprovalRequestBody, ApprovalRequestState, ApprovalStatus,
        REQUEST_LIFETIME, StoredApprovalRequest, UseApprovalBody,
    },
    ports::{
        ApprovalAgent, ApprovalAgents, ApprovalChannels, ApprovalError, ApprovalEventSink,
        ApprovalOpened, ApprovalRepository, NewApprovalRequest,
    },
};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
use uuid::Uuid;

/// In-memory port fakes (feature `test-utils`).
#[cfg(any(test, feature = "test-utils"))]
pub mod fakes;
#[cfg(test)]
mod test;

/// Current time source; injected so tests control expiry without sleeping.
pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

/// Whether asking created a request or found the open one.
#[derive(Debug, PartialEq)]
pub enum Requested {
    /// Newly created.
    Created(AgentApprovalState),
    /// The open request for the same channel, danger and purpose.
    Existing(AgentApprovalState),
}

/// Approval use cases.
pub struct AgentApprovalService {
    /// Requests, answers and the outbox.
    pub repository: Arc<dyn ApprovalRepository>,
    /// Agent teammate admission.
    pub agents: Arc<dyn ApprovalAgents>,
    /// Channel membership.
    pub channels: Arc<dyn ApprovalChannels>,
    /// Delivery of committed facts.
    pub events: Arc<dyn ApprovalEventSink>,
    /// Current time.
    pub clock: Clock,
}

impl AgentApprovalService {
    /// Ask the people in a channel to approve an action. The agent must be in
    /// the channel, and so must everyone it asks; naming nobody asks its
    /// responsible human. An open, unexpired request for the same channel,
    /// danger and purpose is returned instead of a new one.
    #[tracing::instrument(
        name = "agent_approvals.request.create",
        skip_all,
        err,
        fields(
            request_id = tracing::field::Empty,
            channel_id = tracing::field::Empty,
            danger = tracing::field::Empty,
            addressed_count = tracing::field::Empty,
            has_screenshot = tracing::field::Empty,
            outcome = tracing::field::Empty,
        )
    )]
    pub async fn request(
        &self,
        caller: &MacroUserIdStr<'static>,
        body: Result<ApprovalRequestBody, ApprovalError>,
    ) -> Result<Requested, ApprovalError> {
        let span = tracing::Span::current();
        let agent = self.admit(caller).await?;
        let body = body?.validate().ok_or(ApprovalError::Invalid)?;
        span.record("channel_id", tracing::field::display(body.channel));
        span.record("danger", body.danger.as_str());
        span.record("has_screenshot", body.screenshot.is_some());

        let addressed_to = if body.addressed_to.is_empty() {
            vec![agent.responsible_human.clone()]
        } else {
            body.addressed_to
        };
        span.record("addressed_count", addressed_to.len());

        // The agent and everyone it asks must be in the channel now; a channel
        // the agent is not in does not exist for it.
        let mut asked = vec![agent.agent_user_id.clone()];
        asked.extend(addressed_to.iter().cloned());
        let present = self.channels.participants(body.channel, &asked).await?;
        let is_present =
            |user: &MacroUserIdStr<'_>| present.iter().any(|seen| seen.as_ref() == user.as_ref());
        if !is_present(&agent.agent_user_id) {
            span.record("outcome", "not_in_channel");
            return Err(ApprovalError::NotFound);
        }
        if !addressed_to.iter().all(is_present) {
            span.record("outcome", "addressee_not_in_channel");
            return Err(ApprovalError::Invalid);
        }

        let opened = self
            .repository
            .open(NewApprovalRequest {
                id: Uuid::now_v7(),
                team: agent.team_id,
                agent: agent.agent_user_id,
                channel: body.channel,
                danger: body.danger,
                purpose: body.purpose,
                screenshot: body.screenshot,
                addressed_to,
                expires_at: (self.clock)() + REQUEST_LIFETIME,
            })
            .await?;
        let requested = match opened {
            ApprovalOpened::Created(stored) => {
                span.record("outcome", "created");
                span.record("request_id", tracing::field::display(stored.id));
                Requested::Created(self.agent_state(&stored))
            }
            ApprovalOpened::Existing(stored) => {
                span.record("outcome", "existing");
                span.record("request_id", tracing::field::display(stored.id));
                Requested::Existing(self.agent_state(&stored))
            }
        };
        Ok(requested)
    }

    /// The agent's own request; any other is `not_found`.
    #[tracing::instrument(
        name = "agent_approvals.request.agent_state",
        skip_all,
        err,
        fields(request_id = %request, status = tracing::field::Empty)
    )]
    pub async fn agent_request(
        &self,
        caller: &MacroUserIdStr<'static>,
        request: Uuid,
    ) -> Result<AgentApprovalState, ApprovalError> {
        let agent = self.admit(caller).await?;
        let stored = self.own_request(&agent, request).await?;
        let state = self.agent_state(&stored);
        tracing::Span::current().record("status", state.status.as_str());
        Ok(state)
    }

    /// Spend the agent's approval right before it acts: only an approved,
    /// unexpired, unused approval for the same danger, and only once.
    #[tracing::instrument(
        name = "agent_approvals.request.use",
        skip_all,
        err,
        fields(request_id = %request, danger = tracing::field::Empty, outcome = tracing::field::Empty)
    )]
    pub async fn use_approval(
        &self,
        caller: &MacroUserIdStr<'static>,
        request: Uuid,
        body: Result<UseApprovalBody, ApprovalError>,
    ) -> Result<AgentApprovalState, ApprovalError> {
        let span = tracing::Span::current();
        let agent = self.admit(caller).await?;
        let danger = body?.danger;
        span.record("danger", danger.as_str());
        let stored = self.own_request(&agent, request).await?;

        let refused = Self::refusal(&stored, danger, (self.clock)());
        if let Some(refused) = refused {
            span.record("outcome", Self::outcome(refused));
            return Err(refused);
        }

        let Some(used) = self.repository.mark_used(request, danger).await? else {
            // Lost a race with another use, or expired in between.
            let current = self.own_request(&agent, request).await?;
            let refused = Self::refusal(&current, danger, (self.clock)())
                .unwrap_or(ApprovalError::AlreadyUsed);
            span.record("outcome", Self::outcome(refused));
            return Err(refused);
        };
        span.record("outcome", "used");
        Ok(self.agent_state(&used))
    }

    /// A request's state as a person in its channel sees it on its card.
    #[tracing::instrument(
        name = "agent_approvals.request.state",
        skip_all,
        err,
        fields(request_id = %request, status = tracing::field::Empty, can_answer = tracing::field::Empty)
    )]
    pub async fn state(
        &self,
        viewer: &MacroUserIdStr<'static>,
        request: Uuid,
    ) -> Result<ApprovalRequestState, ApprovalError> {
        let stored = self.channel_request(viewer, request).await?;
        let state = self.card_state(&stored, viewer);
        let span = tracing::Span::current();
        span.record("status", state.status.as_str());
        span.record("can_answer", state.can_answer);
        Ok(state)
    }

    /// Approve or decline an open request; only the people it addresses may.
    /// Giving the same answer again returns the card; another answer conflicts.
    #[tracing::instrument(
        name = "agent_approvals.request.answer",
        skip_all,
        err,
        fields(request_id = %request, answer = ?answer, danger = tracing::field::Empty, outcome = tracing::field::Empty)
    )]
    pub async fn answer(
        &self,
        viewer: &MacroUserIdStr<'static>,
        request: Uuid,
        answer: Answer,
    ) -> Result<ApprovalRequestState, ApprovalError> {
        let span = tracing::Span::current();
        let stored = self.channel_request(viewer, request).await?;
        span.record("danger", stored.danger.as_str());
        if !stored.addresses(viewer) {
            span.record("outcome", "forbidden");
            return Err(ApprovalError::Forbidden);
        }

        let answered_status = ApprovalStatus::from(answer);
        match stored.status_at((self.clock)()) {
            ApprovalStatus::Open => {}
            status if status == answered_status => {
                span.record("outcome", "replayed");
                return Ok(self.card_state(&stored, viewer));
            }
            _ => {
                span.record("outcome", "not_open");
                return Err(ApprovalError::NotOpen);
            }
        }

        let answered = match self.repository.answer(request, answer, viewer).await? {
            Some(answered) => answered,
            None => {
                // Answered or expired since the read.
                let current = self.channel_request(viewer, request).await?;
                if current.status_at((self.clock)()) != answered_status {
                    span.record("outcome", "not_open");
                    return Err(ApprovalError::NotOpen);
                }
                span.record("outcome", "replayed");
                current
            }
        };
        span.record("outcome", answered_status.as_str());
        Ok(self.card_state(&answered, viewer))
    }

    /// Deliver committed request events: `created` announces the ask in its
    /// channel, `answered` wakes the agent. Failures are deferred with
    /// backoff; one bad event never holds the rest.
    #[tracing::instrument(
        name = "agent_approvals.deliver",
        skip_all,
        err,
        fields(delivered = tracing::field::Empty, failed = tracing::field::Empty)
    )]
    pub async fn deliver_events(&self) -> Result<usize, ApprovalError> {
        let mut delivered = 0;
        let mut failed = 0;
        for event in self.repository.undelivered_events().await? {
            match self.events.deliver(&event).await {
                Ok(()) => {
                    self.repository.event_delivered(event.id).await?;
                    delivered += 1;
                }
                Err(error) => {
                    failed += 1;
                    self.repository.defer_event(event.id).await?;
                    tracing::warn!(event_id = %event.id, request_id = %event.request.id, error = %error, "agent approval event delivery failed; retained for retry");
                }
            }
        }
        let span = tracing::Span::current();
        span.record("delivered", delivered);
        span.record("failed", failed);
        Ok(delivered)
    }

    /// The admitted agent teammate behind the caller's API key.
    async fn admit(
        &self,
        caller: &MacroUserIdStr<'static>,
    ) -> Result<ApprovalAgent, ApprovalError> {
        self.agents
            .resolve(caller)
            .await?
            .filter(|agent| agent.agent_user_id.as_ref() == caller.as_ref())
            .ok_or(ApprovalError::InvalidAgent)
    }

    async fn own_request(
        &self,
        agent: &ApprovalAgent,
        request: Uuid,
    ) -> Result<StoredApprovalRequest, ApprovalError> {
        self.repository
            .request(request)
            .await?
            .filter(|stored| stored.agent.as_ref() == agent.agent_user_id.as_ref())
            .ok_or(ApprovalError::NotFound)
    }

    /// A request whose channel the viewer is in now; any other is `not_found`.
    async fn channel_request(
        &self,
        viewer: &MacroUserIdStr<'static>,
        request: Uuid,
    ) -> Result<StoredApprovalRequest, ApprovalError> {
        let stored = self
            .repository
            .request(request)
            .await?
            .ok_or(ApprovalError::NotFound)?;
        let present = self
            .channels
            .participants(stored.channel, std::slice::from_ref(viewer))
            .await?;
        if !present.iter().any(|user| user.as_ref() == viewer.as_ref()) {
            return Err(ApprovalError::NotFound);
        }
        Ok(stored)
    }

    /// Why an approval cannot be spent for `danger` at `now`, if it cannot.
    fn refusal(
        stored: &StoredApprovalRequest,
        danger: agent_approval_events::AgentApprovalDanger,
        now: DateTime<Utc>,
    ) -> Option<ApprovalError> {
        if stored.danger != danger {
            return Some(ApprovalError::DangerMismatch);
        }
        match stored.status_at(now) {
            ApprovalStatus::Open | ApprovalStatus::Declined => Some(ApprovalError::NotApproved),
            ApprovalStatus::Expired => Some(ApprovalError::Expired),
            ApprovalStatus::Approved if stored.used_at.is_some() => {
                Some(ApprovalError::AlreadyUsed)
            }
            ApprovalStatus::Approved if now >= stored.expires_at => Some(ApprovalError::Expired),
            ApprovalStatus::Approved => None,
        }
    }

    fn outcome(refused: ApprovalError) -> &'static str {
        match refused {
            ApprovalError::DangerMismatch => "danger_mismatch",
            ApprovalError::NotApproved => "not_approved",
            ApprovalError::Expired => "expired",
            ApprovalError::AlreadyUsed => "already_used",
            _ => "refused",
        }
    }

    fn agent_state(&self, stored: &StoredApprovalRequest) -> AgentApprovalState {
        AgentApprovalState {
            request_id: stored.id,
            status: stored.status_at((self.clock)()),
            danger: stored.danger,
            expires_at: stored.expires_at,
            answered_at: stored.answered_at,
            used_at: stored.used_at,
        }
    }

    fn card_state(
        &self,
        stored: &StoredApprovalRequest,
        viewer: &MacroUserIdStr<'_>,
    ) -> ApprovalRequestState {
        let status = stored.status_at((self.clock)());
        ApprovalRequestState {
            status,
            answered_by: stored.answered_by.clone(),
            answered_at: stored.answered_at,
            expires_at: stored.expires_at,
            can_answer: status == ApprovalStatus::Open && stored.addresses(viewer),
        }
    }
}
