//! Capabilities the agent vault requires. Policy stays in the agent service.
use agent_wake::WakeId;

use super::{
    AgentAccessRow, AgentAction, Attribution, DirectoryAgent, StoredRequestStatus,
    credential_request::{CredentialNeed, Settlement, StoredCredentialRequest},
};
use crate::models::{Error, ItemId, Permission, Record, TeamId, TotpKeyId};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

// Ports are object-safe (`Arc<dyn Port>`) for composition, so they use async_trait.

/// Authoritative agent account facts, owned by the agent platform.
#[async_trait::async_trait]
pub trait AgentDirectory: Send + Sync {
    /// Resolve the agent behind an API-key user; `None` when it is not an agent
    /// the directory knows. Dependency failures are errors, never admission.
    async fn resolve(
        &self,
        api_key_user: &MacroUserIdStr<'_>,
    ) -> Result<Option<DirectoryAgent>, Error>;
}

/// Agent vault rollout and provider presence; every off, missing or failed
/// evaluation is reported as disabled.
#[async_trait::async_trait]
pub trait AgentAvailability: Send + Sync {
    /// The user's own snapshot enables both the Passwords and agent-vault keys.
    /// Evaluated for the agent's responsible human on agent routes (targeting
    /// never matches an agent's account) and for the reviewer on human review
    /// routes.
    async fn agent_vault_enabled(&self, user: &MacroUserIdStr<'_>) -> bool;
    /// Provider configuration is present. Never performs provider I/O.
    fn provider_configured(&self) -> bool;
}

/// One fixed agent audit entry; never values, names, URLs or query text.
#[derive(Clone, Debug)]
pub struct AgentAudit {
    /// Team of the item.
    pub team: TeamId,
    /// Audited item.
    pub item: ItemId,
    /// Principal acting: the agent, or the human reviewer.
    pub actor: MacroUserIdStr<'static>,
    /// Agent the entry is about.
    pub agent: MacroUserIdStr<'static>,
    /// Untrusted correlation of an agent's own action; `None` for a reviewer's.
    pub attribution: Option<Attribution>,
    /// Fixed action.
    pub action: AgentAction,
    /// Permission revision after the action, when it concerns access.
    pub permission_revision: Option<i64>,
    /// Item version a credential fetch read.
    pub item_version: Option<i32>,
    /// Idempotency key of the entry.
    pub event_id: Uuid,
    /// Channel of the card the action was taken from, when it was.
    pub card_channel: Option<Uuid>,
}

/// The agent publishing a write intent or enrollment, retained for its audit.
#[derive(Clone, Debug)]
pub struct IntentAgent {
    /// Publishing agent.
    pub agent: MacroUserIdStr<'static>,
    /// Wake correlation of the original attempt.
    pub wake: WakeId,
    /// Audited action: create or update for intents, TOTP setup for enrollments.
    pub action: AgentAction,
}

/// Lifecycle state of an enrollment generation; stored as its snake_case name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum EnrollmentState {
    /// Staged, not yet active.
    Pending,
    /// The item's active generation.
    Active,
    /// Replaced or removed.
    Retired,
}

/// Bounds the repository enforces inside one request transaction.
#[derive(Clone, Copy, Debug)]
pub struct RequestLimits {
    /// Wait after a denial before the same agent may re-request the item.
    pub denied_cooldown: chrono::Duration,
    /// New requests an agent may make per team within `window`.
    pub max_new_requests: i64,
    /// Rate window.
    pub window: chrono::Duration,
}

/// Bound on one agent's credential fetches of one item.
#[derive(Clone, Copy, Debug)]
pub struct FetchLimits {
    /// Fetches allowed within `window`.
    pub max_fetches: u32,
    /// Rate window.
    pub window: chrono::Duration,
}

/// Outcome of recording a credential fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchAdmission {
    /// Within the limit; the audit entry is committed.
    Recorded,
    /// Rejected until the given time; nothing was recorded.
    RetryAt(DateTime<Utc>),
}

/// A committed hint that an item an agent may use as a credential changed, or
/// that the agent's access to it ended: drop any cached value. Grants nothing.
#[derive(Clone, Debug)]
pub struct CredentialEvent {
    /// Outbox id; also the delivery idempotency key.
    pub id: Uuid,
    /// Team of the item.
    pub team: TeamId,
    /// Item.
    pub item: ItemId,
    /// Addressed agent.
    pub agent: MacroUserIdStr<'static>,
}

/// Outcome of one request attempt, decided atomically with its effects.
#[derive(Clone, Debug)]
pub enum RequestOutcome {
    /// A new pending request committed with its audit and notification event.
    Created(AgentAccessRow),
    /// The existing pending request; nothing new was recorded.
    Deduplicated(AgentAccessRow),
    /// Rejected until the given time.
    RetryAt(DateTime<Utc>),
}

/// A new request committed atomically with its audit and notification event.
#[derive(Clone, Debug)]
pub struct NewRequest {
    /// Team of the item.
    pub team: TeamId,
    /// Requested item.
    pub item: ItemId,
    /// Requesting agent.
    pub agent: MacroUserIdStr<'static>,
    /// Wake correlation.
    pub wake: WakeId,
    /// Requested permission.
    pub permission: Permission,
    /// Human creator to notify alongside current team administrators.
    pub human_creator: Option<MacroUserIdStr<'static>>,
    /// New request id.
    pub request_id: Uuid,
    /// Item display name, frozen into the reviewer notification.
    pub item_name: String,
    /// Enforced bounds.
    pub limits: RequestLimits,
    /// The credential request card this request answers, settled in the same
    /// transaction with the new or deduplicated request; a card no longer
    /// open fails the whole request with `Conflict`.
    pub card: Option<CardSettlement>,
}

/// A grant/approval transition committed atomically with the item's grants,
/// the request state, its audit entry and the agent's resolution event.
#[derive(Clone)]
pub struct AccessTransition {
    /// Item after the transition, carrying its new grants. Saved with the
    /// metadata revision CAS against `record.revision`.
    pub record: Record,
    /// Agent concerned.
    pub agent: MacroUserIdStr<'static>,
    /// Standing approval after the transition.
    pub approved: bool,
    /// Expected request revision (resolve) or permission revision (revoke).
    pub expected: Expected,
    /// New request status, when the transition resolves or revokes a request.
    pub request_status: Option<StoredRequestStatus>,
    /// Whether the grant or approval changes, advancing the permission revision.
    pub permission_changed: bool,
    /// Human reviewer.
    pub reviewer: MacroUserIdStr<'static>,
    /// Audited action.
    pub action: AgentAction,
    /// The credential request card this transition answers, settled in the
    /// same transaction; a card no longer open fails it with `Conflict`.
    pub card: Option<CardSettlement>,
}

/// Compare-and-set guard of a transition.
#[derive(Clone, Copy, Debug)]
pub enum Expected {
    /// The pending request id and its revision.
    Request {
        /// Request id under review.
        id: Uuid,
        /// Request revision observed by the reviewer.
        revision: i64,
    },
    /// The agent's permission revision on the item.
    PermissionRevision(i64),
}

/// A pending request listed for review.
#[derive(Clone)]
pub struct PendingRequest {
    /// Item record.
    pub record: Record,
    /// Requesting agent.
    pub agent: MacroUserIdStr<'static>,
    /// Stored access facts including the pending request.
    pub row: AgentAccessRow,
}

/// A committed request transition awaiting delivery.
#[derive(Clone, Debug)]
pub struct AccessEvent {
    /// Outbox id; also the delivery idempotency key.
    pub id: Uuid,
    /// Team of the item.
    pub team: TeamId,
    /// Item.
    pub item: ItemId,
    /// Current item display name, for reviewer notifications.
    pub item_name: String,
    /// Agent addressed by resolution events.
    pub agent: MacroUserIdStr<'static>,
    /// Request.
    pub request_id: Uuid,
    /// New status; `Pending` announces a request to its reviewers.
    pub status: StoredRequestStatus,
    /// Humans to notify of a pending request, resolved at commit.
    pub reviewers: Vec<MacroUserIdStr<'static>>,
}

/// Agent persistence beside the human repository. Values never cross it.
#[async_trait::async_trait]
pub trait AgentRepository: Send + Sync {
    /// Publish an agent's metadata intent before a value write, retaining the
    /// agent identity whose audit completes with the intent. Serialized with team
    /// closure; rejects non-agent publishers and, for an existing item, an agent
    /// without a current usable Edit grant. A retry must match the stored
    /// publisher and action exactly; its original wake is kept.
    async fn stage(
        &self,
        operation: Uuid,
        record: &Record,
        publisher: &IntentAgent,
    ) -> Result<(), Error>;
    /// Persist a pending enrollment retaining the agent identity audited at activation.
    async fn stage_totp(
        &self,
        team: TeamId,
        item: ItemId,
        key: TotpKeyId,
        publisher: &IntentAgent,
    ) -> Result<(), Error>;
    /// The item and state of an enrollment generation in the team.
    async fn enrollment(
        &self,
        team: TeamId,
        key: TotpKeyId,
    ) -> Result<Option<(ItemId, EnrollmentState)>, Error>;
    /// Live items the agent may discover, newest first, after `after`.
    async fn catalog(
        &self,
        team: TeamId,
        agent: &MacroUserIdStr<'_>,
        query: &str,
        after: Option<ItemId>,
        limit: u8,
    ) -> Result<Vec<Record>, Error>;
    /// Stored access facts of the agent on the items.
    async fn access(
        &self,
        team: TeamId,
        items: &[ItemId],
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Vec<(ItemId, AgentAccessRow)>, Error>;
    /// Record audit entries.
    async fn audit(&self, entries: &[AgentAudit]) -> Result<(), Error>;
    /// Record one credential fetch's audit entry unless the agent's fetches of
    /// the item within the window already reached the limit.
    async fn record_credential_fetch(
        &self,
        entry: &AgentAudit,
        limits: FetchLimits,
    ) -> Result<FetchAdmission, Error>;
    /// A bounded batch of due undelivered credential hints, oldest due first.
    async fn undelivered_credential_events(&self) -> Result<Vec<CredentialEvent>, Error>;
    /// Mark a credential hint delivered.
    async fn credential_event_delivered(&self, id: Uuid) -> Result<(), Error>;
    /// Postpone a failed credential hint with bounded exponential backoff.
    async fn defer_credential_event(&self, id: Uuid) -> Result<(), Error>;
    /// Create, deduplicate or reject a request within one transaction.
    async fn request(&self, request: NewRequest) -> Result<RequestOutcome, Error>;
    /// Apply a grant/approval transition within one transaction.
    async fn transition(&self, transition: AccessTransition) -> Result<AgentAccessRow, Error>;
    /// Pending requests on the team, optionally only items created by one of
    /// `creators`, ordered by request id after `after`.
    async fn pending(
        &self,
        team: TeamId,
        creators: Option<&[MacroUserIdStr<'static>]>,
        after: Option<Uuid>,
        limit: u8,
    ) -> Result<Vec<PendingRequest>, Error>;
    /// The agent and access facts of one request on the item.
    async fn find_request(
        &self,
        team: TeamId,
        item: ItemId,
        request: Uuid,
    ) -> Result<Option<(MacroUserIdStr<'static>, AgentAccessRow)>, Error>;
    /// Every agent with an access row on the item, ordered by agent id after `after`.
    async fn item_access(
        &self,
        team: TeamId,
        item: ItemId,
        after: Option<&MacroUserIdStr<'_>>,
        limit: u8,
    ) -> Result<Vec<(MacroUserIdStr<'static>, AgentAccessRow)>, Error>;
    /// One agent's access across the team: live items holding its Agent grant
    /// or its pending request, optionally only items created by one of
    /// `creators`, with its access row when it has one, ordered by item id
    /// after `after`.
    async fn agent_access(
        &self,
        team: TeamId,
        agent: &MacroUserIdStr<'_>,
        creators: Option<&[MacroUserIdStr<'static>]>,
        after: Option<ItemId>,
        limit: u8,
    ) -> Result<Vec<(Record, Option<AgentAccessRow>)>, Error>;
    /// A bounded batch of due undelivered events, oldest due first.
    async fn undelivered(&self) -> Result<Vec<AccessEvent>, Error>;
    /// Mark an event delivered.
    async fn delivered(&self, id: Uuid) -> Result<(), Error>;
    /// Postpone a failed event with bounded exponential backoff.
    async fn defer(&self, id: Uuid) -> Result<(), Error>;
}

/// A person's settlement of an open credential request, from its card.
#[derive(Clone, Debug)]
pub struct CardSettlement {
    /// Team of the request.
    pub team: TeamId,
    /// The request.
    pub request: Uuid,
    /// Its channel, recorded on the audit entries the answer makes.
    pub channel: Uuid,
    /// The outcome.
    pub settlement: Settlement,
    /// Item answered with; `None` for a decline.
    pub item: Option<ItemId>,
    /// Who settled it.
    pub answered_by: MacroUserIdStr<'static>,
}

/// A new credential request.
#[derive(Clone, Debug)]
pub struct NewCredentialRequest {
    /// New request id, UUIDv7.
    pub id: Uuid,
    /// Team whose vault answers it.
    pub team: TeamId,
    /// Asking agent.
    pub agent: MacroUserIdStr<'static>,
    /// Channel it asks in.
    pub channel: Uuid,
    /// What it needs.
    pub need: CredentialNeed,
    /// Site, untrusted.
    pub host: Option<String>,
    /// Why, untrusted.
    pub purpose: String,
    /// People asked.
    pub addressed_to: Vec<MacroUserIdStr<'static>>,
    /// Wake it asked in.
    pub wake: WakeId,
    /// When it lapses unanswered.
    pub expires_at: DateTime<Utc>,
    /// New requests an agent may make per team within the window.
    pub limits: RequestLimits,
}

/// Outcome of asking, decided atomically with its `created` event.
#[derive(Clone, Debug)]
pub enum CredentialRequestOpened {
    /// A new open request, committed with its `created` event.
    Created(StoredCredentialRequest),
    /// The open, unexpired request for the same ask; nothing was recorded.
    Existing(StoredCredentialRequest),
    /// Over the rate limit until the given time.
    RetryAt(DateTime<Utc>),
}

/// Which fact a credential request event announces; stored as its snake_case name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum CredentialRequestEventKind {
    /// The agent asked: announce it in its channel.
    Created,
    /// A person settled it: hint the agent.
    Answered,
}

/// A committed credential request fact awaiting delivery.
#[derive(Clone, Debug)]
pub struct CredentialRequestEvent {
    /// Outbox id; also the delivery idempotency key.
    pub id: Uuid,
    /// Which fact.
    pub kind: CredentialRequestEventKind,
    /// The request as it is now (its settled state is final).
    pub request: StoredCredentialRequest,
    /// The trace context of the request that enqueued it.
    pub traceparent: Option<String>,
}

/// Credential request persistence. Values never cross it.
#[async_trait::async_trait]
pub trait CredentialRequestRepository: Send + Sync {
    /// Mark the agent's open requests for the same ask that are past expiry
    /// expired, then return the open one or create one with its `created`
    /// event, within the agent's per-team rate limit, in one transaction.
    async fn open_credential_request(
        &self,
        request: NewCredentialRequest,
    ) -> Result<CredentialRequestOpened, Error>;
    /// One request of the team.
    async fn credential_request(
        &self,
        team: TeamId,
        request: Uuid,
    ) -> Result<Option<StoredCredentialRequest>, Error>;
    /// Settle an open, unexpired request with its `answered` event; any other
    /// state is `Conflict`.
    async fn settle_credential_request(
        &self,
        settlement: &CardSettlement,
    ) -> Result<StoredCredentialRequest, Error>;
    /// A bounded batch of due undelivered events, oldest due first.
    async fn undelivered_credential_request_events(
        &self,
    ) -> Result<Vec<CredentialRequestEvent>, Error>;
    /// Mark an event delivered.
    async fn credential_request_event_delivered(&self, id: Uuid) -> Result<(), Error>;
    /// Postpone a failed event with bounded exponential backoff.
    async fn defer_credential_request_event(&self, id: Uuid) -> Result<(), Error>;
}

/// Current channel membership, owned by the channels domain.
#[async_trait::async_trait]
pub trait AgentChannels: Send + Sync {
    /// Those of `users` who are current participants of the channel.
    async fn participants(
        &self,
        channel: Uuid,
        users: &[MacroUserIdStr<'static>],
    ) -> Result<Vec<MacroUserIdStr<'static>>, Error>;
    /// The team a team channel belongs to; `None` for any other channel
    /// (a DM or a private channel), or one that doesn't exist.
    async fn team(&self, channel: Uuid) -> Result<Option<TeamId>, Error>;
}

/// Delivers committed request events: resolution hints to the agent and
/// pending-request notifications to reviewers. Events grant nothing.
#[async_trait::async_trait]
pub trait AccessEventSink: Send + Sync {
    /// Deliver at least once; `event.id` deduplicates.
    async fn deliver(&self, event: &AccessEvent) -> Result<(), Error>;
    /// Deliver a credential hint to its agent at least once; `event.id`
    /// deduplicates.
    async fn deliver_credential_changed(&self, event: &CredentialEvent) -> Result<(), Error>;
    /// Deliver a credential request fact at least once; `event.id`
    /// deduplicates.
    async fn deliver_credential_request(&self, event: &CredentialRequestEvent)
    -> Result<(), Error>;
}
