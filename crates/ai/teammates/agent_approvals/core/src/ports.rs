//! Capabilities approvals require. Policy stays in the service.
use super::models::{Answer, StoredApprovalRequest};
use agent_approval_events::{AgentApprovalDanger, AgentApprovalScreenshot};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// Approval failures. Ports report only `Unavailable`; the service decides
/// the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ApprovalError {
    /// The caller is not an admitted agent teammate.
    #[error("not an admitted agent")]
    InvalidAgent,
    /// No such request for this caller.
    #[error("not found")]
    NotFound,
    /// Invalid body.
    #[error("invalid request")]
    Invalid,
    /// The caller may not answer this request.
    #[error("forbidden")]
    Forbidden,
    /// The request is no longer open.
    #[error("not open")]
    NotOpen,
    /// The request is not approved.
    #[error("not approved")]
    NotApproved,
    /// The request, or its approval, expired.
    #[error("expired")]
    Expired,
    /// The approval was already spent.
    #[error("already used")]
    AlreadyUsed,
    /// The action is not the one approved.
    #[error("danger mismatch")]
    DangerMismatch,
    /// A dependency failed.
    #[error("unavailable")]
    Unavailable,
}

/// An admitted agent teammate.
#[derive(Clone, Debug)]
pub struct ApprovalAgent {
    /// The agent account.
    pub agent_user_id: MacroUserIdStr<'static>,
    /// Its team.
    pub team_id: Uuid,
    /// The human who answers for it.
    pub responsible_human: MacroUserIdStr<'static>,
}

/// Agent teammate admission, owned by `team_agents`.
#[async_trait::async_trait]
pub trait ApprovalAgents: Send + Sync {
    /// The admitted agent behind an API key's user; `None` for anyone else.
    async fn resolve(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> Result<Option<ApprovalAgent>, ApprovalError>;
}

/// Current channel membership, owned by the channels domain.
#[async_trait::async_trait]
pub trait ApprovalChannels: Send + Sync {
    /// Those of `users` who are current participants of the channel.
    async fn participants(
        &self,
        channel: Uuid,
        users: &[MacroUserIdStr<'static>],
    ) -> Result<Vec<MacroUserIdStr<'static>>, ApprovalError>;
}

/// A new approval request.
#[derive(Clone, Debug)]
pub struct NewApprovalRequest {
    /// New request id, UUIDv7.
    pub id: Uuid,
    /// The agent's team.
    pub team: Uuid,
    /// Asking agent.
    pub agent: MacroUserIdStr<'static>,
    /// Channel it asks in.
    pub channel: Uuid,
    /// What makes the action dangerous.
    pub danger: AgentApprovalDanger,
    /// The question, untrusted.
    pub purpose: String,
    /// What it is about to do.
    pub screenshot: Option<AgentApprovalScreenshot>,
    /// People asked.
    pub addressed_to: Vec<MacroUserIdStr<'static>>,
    /// When it lapses unanswered.
    pub expires_at: DateTime<Utc>,
}

/// Outcome of asking, decided atomically with its `created` event.
#[derive(Clone, Debug)]
pub enum ApprovalOpened {
    /// A new open request, committed with its `created` event.
    Created(StoredApprovalRequest),
    /// The open, unexpired request for the same ask; nothing was recorded.
    Existing(StoredApprovalRequest),
}

/// Which fact an approval event announces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalEventKind {
    /// The agent asked: announce it in its channel.
    Created,
    /// A person answered: wake the agent.
    Answered,
}

/// A committed approval fact awaiting delivery.
#[derive(Clone, Debug)]
pub struct ApprovalEvent {
    /// Outbox id; also the delivery idempotency key.
    pub id: Uuid,
    /// Which fact.
    pub kind: ApprovalEventKind,
    /// The request as it is now (an answer is final).
    pub request: StoredApprovalRequest,
}

/// Approval request persistence and its outbox.
#[async_trait::async_trait]
pub trait ApprovalRepository: Send + Sync {
    /// Mark the agent's lapsed open request for the same ask expired, then
    /// return the open one or create one with its `created` event, in one
    /// transaction.
    async fn open(&self, request: NewApprovalRequest) -> Result<ApprovalOpened, ApprovalError>;
    /// One request.
    async fn request(&self, id: Uuid) -> Result<Option<StoredApprovalRequest>, ApprovalError>;
    /// Answer an open, unexpired request with its `answered` event; `None`
    /// when it is no longer open.
    async fn answer(
        &self,
        id: Uuid,
        answer: Answer,
        answered_by: &MacroUserIdStr<'static>,
    ) -> Result<Option<StoredApprovalRequest>, ApprovalError>;
    /// Spend an approved, unexpired, unused approval for `danger`; `None` when
    /// it is not that.
    async fn mark_used(
        &self,
        id: Uuid,
        danger: AgentApprovalDanger,
    ) -> Result<Option<StoredApprovalRequest>, ApprovalError>;
    /// A bounded batch of due undelivered events, oldest due first.
    async fn undelivered_events(&self) -> Result<Vec<ApprovalEvent>, ApprovalError>;
    /// Mark an event delivered.
    async fn event_delivered(&self, id: Uuid) -> Result<(), ApprovalError>;
    /// Postpone a failed event with bounded exponential backoff.
    async fn defer_event(&self, id: Uuid) -> Result<(), ApprovalError>;
}

/// Publishes committed approval facts.
#[async_trait::async_trait]
pub trait ApprovalEventSink: Send + Sync {
    /// Deliver a fact at least once; `event.id` deduplicates.
    async fn deliver(&self, event: &ApprovalEvent) -> Result<(), ApprovalError>;
}
