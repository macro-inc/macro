//! What the service needs from outside: the SDK catalog, the policy store,
//! and the agents directory.

use std::future::Future;

use agent_session_id::AgentSessionId;
use bot_id::BotId;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use super::model::{
    CatalogEntity, EntityName, EntryWrite, MethodClass, MethodKey, PermissionError,
    PermissionState, PolicyEntry, PolicyId, SessionEntry, SetBy,
};

/// The SDK's method catalog: the vocabulary policies are written in. Built
/// from the generated catalog (`crates/ai/code_mode/sdk_catalog`); read only, in memory.
pub trait Catalog: Send + Sync + 'static {
    /// The method's entity and kind, or `None` when the SDK has no such method.
    fn method(&self, key: &MethodKey) -> Option<MethodClass<'_>>;

    /// Whether the SDK has the entity.
    fn has_entity(&self, entity: &EntityName) -> bool;

    /// Every entity with its methods, for people choosing what to set.
    fn entities(&self) -> &[CatalogEntity];
}

/// What a resolution reads, as one snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolutionInputs {
    /// The entries of the agent's policy; empty when the person has none for
    /// the agent yet.
    pub policy: Vec<PolicyEntry>,
    /// The session's entries for the methods asked about.
    pub session: Vec<SessionEntry>,
}

/// An agent on a policy, and since when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyAgent {
    /// The agent.
    pub agent: BotId,
    /// When it was pointed at the policy.
    pub since: DateTime<Utc>,
}

/// An agent's policy as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAgentPolicy {
    /// The policy.
    pub policy_id: PolicyId,
    /// Its entries, ordered by target type and key.
    pub entries: Vec<PolicyEntry>,
    /// Every agent of the person on it, this one included.
    pub agents: Vec<PolicyAgent>,
}

/// How a [`PolicyStore::write_entries`] went.
#[derive(Debug)]
pub enum WriteOutcome {
    /// The person has no such policy.
    NotFound,
    /// The plan refused; nothing was written.
    Refused(PermissionError),
    /// Written: the policy's entries afterwards.
    Written(Vec<PolicyEntry>),
}

/// Policies, their entries, which policy each agent uses, and session
/// entries. Every call is scoped to one person (`user`): it reads and writes
/// only that person's rows, so a policy id or session id of someone else's
/// behaves as if it didn't exist.
pub trait PolicyStore: Send + Sync + 'static {
    /// The adapter's error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The agent's policy entries and the session's entries for `methods`, in
    /// one snapshot. Writes nothing: an agent without a policy reads none.
    fn resolution_inputs(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        session: Option<AgentSessionId>,
        methods: &[MethodKey],
    ) -> impl Future<Output = Result<ResolutionInputs, Self::Err>> + Send;

    /// The agent's policy, creating an empty one for it when it has none.
    /// Safe to race: concurrent calls agree on one policy.
    fn ensure_agent_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> impl Future<Output = Result<PolicyId, Self::Err>> + Send;

    /// The agent's policy with its entries and agents, or `None` when it has
    /// none.
    fn agent_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> impl Future<Output = Result<Option<StoredAgentPolicy>, Self::Err>> + Send;

    /// Change a policy's entries in one transaction: lock the policy, read its
    /// entries, ask `plan` for the writes, and apply them, recording `set_by`
    /// on each entry set.
    fn write_entries<Plan>(
        &self,
        user: &MacroUserIdStr<'static>,
        policy: PolicyId,
        set_by: SetBy,
        plan: Plan,
    ) -> impl Future<Output = Result<WriteOutcome, Self::Err>> + Send
    where
        Plan: FnOnce(&[PolicyEntry]) -> Result<Vec<EntryWrite>, PermissionError> + Send;

    /// Set `methods` to `state` in the session, for this person.
    fn set_session_entries(
        &self,
        user: &MacroUserIdStr<'static>,
        session: AgentSessionId,
        methods: &[MethodKey],
        state: PermissionState,
        set_by: SetBy,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Point the agent at `policy` (one of the person's) and delete the policy
    /// it used before if no agent uses that one any more.
    fn point_agent(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        policy: PolicyId,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Give the agent a policy of its own: when another agent shares its
    /// policy, a copy of that policy's entries under a new id; when none
    /// does, the one it has; when it has none, a new empty one. Under the
    /// policy's lock, so a concurrent edit lands in the copy or the original
    /// as a whole.
    fn detach_agent(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> impl Future<Output = Result<PolicyId, Self::Err>> + Send;
}

/// Which agents a person may set permissions for.
pub trait AgentDirectory: Send + Sync + 'static {
    /// The adapter's error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Whether `user` can use `agent`: a first-party agent, or one they can
    /// manage or start a session with.
    fn usable(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// Whether agent permissions are on for a person: the
/// [`AGENT_PERMISSIONS_FLAG`](super::AGENT_PERMISSIONS_FLAG) rollout. A flag
/// that can't be read counts as off.
pub trait PermissionsRollout: Send + Sync + 'static {
    /// On for `user`.
    fn enabled(&self, user: &MacroUserIdStr<'static>) -> impl Future<Output = bool> + Send;
}
