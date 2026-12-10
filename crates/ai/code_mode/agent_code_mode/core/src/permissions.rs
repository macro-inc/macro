//! Ports for agent permissions: the vocabulary the gate and the permission
//! tools share, and the policy and catalog they read. The real adapters are
//! the `agent_permissions` policy crate and the `sdk_catalog` kind table;
//! [`fake`] holds in-memory stand-ins for tests.

use agent_session_core::model::AgentSessionId;
use async_trait::async_trait;
use bot_id::BotId;
use macro_user_id::user_id::MacroUserIdStr;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;
use uuid::Uuid;

#[cfg(any(test, feature = "test-utils"))]
pub mod fake;
#[cfg(test)]
mod test;

/// What a method does, from its SDK tag: `@readonly`, `@write`, `@send` or
/// `@destructive`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
    specta::Type,
)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Reads without changing anything.
    Read,
    /// Creates or changes something.
    Write,
    /// Sends something to people (email, messages).
    Send,
    /// Deletes, overwrites or cancels something.
    Delete,
}

impl Kind {
    /// The wire name: `read`, `write`, `send` or `delete`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Send => "send",
            Self::Delete => "delete",
        }
    }
}

/// A method as called on its receiver: the namespace path for namespace
/// calls (`tasks.create`), the class name for object calls (`Task.rename`).
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
    specta::Type,
)]
#[serde(transparent)]
pub struct MethodKey(pub String);

impl MethodKey {
    /// The key as written, e.g. `Task.rename`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MethodKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for MethodKey {
    fn from(key: &str) -> Self {
        Self(key.to_owned())
    }
}

/// What a policy entry applies to. JSON: `{ "kind" }`, `{ "entity", "kind" }`
/// or `{ "method" }`, nothing else.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema, specta::Type,
)]
#[serde(untagged)]
pub enum Target {
    /// Every method of one kind.
    Kind {
        /// The kind.
        kind: Kind,
    },
    /// Every method of one kind in one SDK entity.
    EntityKind {
        /// The SDK entity, e.g. `tasks` or `crm`.
        entity: String,
        /// The kind.
        kind: Kind,
    },
    /// One method.
    Method {
        /// The method key, e.g. `Task.rename`.
        method: MethodKey,
    },
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kind { kind } => write!(f, "kind {}", kind.as_str()),
            Self::EntityKind { entity, kind } => write!(f, "{entity} × {}", kind.as_str()),
            Self::Method { method } => write!(f, "method {method}"),
        }
    }
}

// Written by hand so a malformed target names what is wrong instead of
// serde's "did not match any variant".
impl<'de> Deserialize<'de> for Target {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            kind: Option<Kind>,
            entity: Option<String>,
            method: Option<MethodKey>,
        }
        let raw = Raw::deserialize(deserializer)?;
        match (raw.kind, raw.entity, raw.method) {
            (Some(kind), None, None) => Ok(Self::Kind { kind }),
            (Some(kind), Some(entity), None) => Ok(Self::EntityKind { entity, kind }),
            (None, None, Some(method)) => Ok(Self::Method { method }),
            _ => Err(serde::de::Error::custom(
                "a target is { kind }, { entity, kind } or { method }",
            )),
        }
    }
}

/// What happens when an agent calls a method. Ordered by strictness:
/// `Allow < Ask < Deny`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
    specta::Type,
)]
#[serde(rename_all = "lowercase")]
pub enum PermissionState {
    /// Runs without asking.
    Allow,
    /// Waits for the session owner's approval.
    Ask,
    /// Never runs.
    Deny,
}

impl PermissionState {
    /// The wire name: `allow`, `ask` or `deny`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }
}

/// Where a resolved state came from, most specific first.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// The session's own entry for the method.
    Session,
    /// The policy's entry for the method.
    Method,
    /// The policy's entry for the method's entity and kind.
    EntityKind,
    /// The policy's entry for the method's kind.
    Kind,
    /// Nothing set: the fallback constant.
    Default,
    /// The SDK doesn't know the method, so it is denied.
    Unknown,
}

/// One SDK method as the catalog describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct MethodInfo {
    /// The method key.
    pub method: MethodKey,
    /// Its SDK entity, e.g. `tasks`.
    pub entity: String,
    /// The entity's display name, e.g. `Tasks`.
    pub entity_label: String,
    /// Its kind.
    pub kind: Kind,
    /// One line on what it does.
    pub summary: String,
}

/// A method's resolved state for one session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The method asked about.
    pub method: MethodKey,
    /// Its state.
    pub state: PermissionState,
    /// Where the state came from.
    pub level: Level,
}

/// A target's effective state: the most specific entry covering it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effective {
    /// The target asked about.
    pub target: Target,
    /// Its effective state.
    pub state: PermissionState,
    /// Where the state came from.
    pub level: Level,
}

/// Who set a policy entry.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(rename_all = "lowercase")]
pub enum SetBy {
    /// A person, in settings or by answering an approval.
    Person,
    /// An agent, which may only tighten.
    Agent,
}

/// The id of a policy, shared by every agent that uses it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type,
)]
#[serde(transparent)]
pub struct PolicyId(
    #[schemars(with = "String")]
    #[specta(type = String)]
    pub Uuid,
);

impl fmt::Display for PolicyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// One entry someone set on a policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyEntry {
    /// What it applies to.
    pub target: Target,
    /// The state set.
    pub state: PermissionState,
    /// Who set it.
    pub set_by: SetBy,
}

/// The policy an agent uses, as set (sparse: only what someone set).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyView {
    /// The policy's id.
    pub policy_id: PolicyId,
    /// What someone set on it.
    pub entries: Vec<PolicyEntry>,
}

/// The SDK's methods, entities and kinds. Real: `sdk_catalog`.
pub trait MethodCatalog: Send + Sync + 'static {
    /// The method, or `None` when the SDK doesn't have it.
    fn describe(&self, method: &MethodKey) -> Option<MethodInfo>;
    /// The entity's display name, or `None` when the SDK doesn't have it.
    fn entity_label(&self, entity: &str) -> Option<String>;
    /// Every method `target` covers, in catalog order; empty for an
    /// unknown entity or method.
    fn methods(&self, target: &Target) -> Vec<MethodInfo>;
}

/// Why a policy call failed.
#[derive(Debug, thiserror::Error)]
pub enum PermissionsError {
    /// `tighten` was handed an entry looser than the target's current
    /// effective state; nothing was set.
    #[error("{target}: {} is looser than its current state; agents can only tighten", .state.as_str())]
    NotStricter {
        /// The entry's target.
        target: Target,
        /// The state asked for.
        state: PermissionState,
    },
    /// The policy store failed.
    #[error("agent permissions are unavailable")]
    Internal(rootcause::Report),
}

/// The policies agents run under. Real: `agent_permissions`.
// `async_trait`: tools and the gate hold it as `Arc<dyn AgentPolicies>`.
#[async_trait]
pub trait AgentPolicies: Send + Sync + 'static {
    /// Each method's state for `agent` acting for `user` in `session`, in
    /// the order asked. An unknown method resolves to deny.
    async fn resolve(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        session: AgentSessionId,
        methods: &[MethodKey],
    ) -> Result<Vec<Resolved>, PermissionsError>;

    /// Allow `methods` for the rest of `session` (a person's "Allow in this
    /// session").
    async fn allow_for_session(
        &self,
        session: AgentSessionId,
        methods: &[MethodKey],
    ) -> Result<(), PermissionsError>;

    /// The policy `agent` uses for `user`, as set.
    async fn view(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<PolicyView, PermissionsError>;

    /// Each target's effective state in `session`, in the order asked.
    async fn effective(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        session: AgentSessionId,
        targets: &[Target],
    ) -> Result<Vec<Effective>, PermissionsError>;

    /// Set entries on the agent's policy with `set_by` agent. Refuses any
    /// entry looser than the target's current effective state: agents only
    /// tighten.
    async fn tighten(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        entries: &[(Target, PermissionState)],
    ) -> Result<PolicyView, PermissionsError>;
}
