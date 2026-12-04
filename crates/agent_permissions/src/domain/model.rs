//! Permission states, what an entry covers, who set it, what a resolution
//! reports, the catalog's vocabulary, and the views the API returns.

#[cfg(test)]
mod test;

use agent_fold::domain::log::AgentSessionId;
use bot_id::BotId;
use chrono::{DateTime, Utc};
use macro_uuid::Uuid;
use nom::branch::alt;
use nom::bytes::complete::{tag, take_while, take_while1};
use nom::character::complete::char;
use nom::combinator::{all_consuming, map_res, recognize};
use nom::multi::many1;
use nom::sequence::preceded;
use nom::{Finish, IResult, Parser};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The longest entity name or method key a policy can name.
pub const MAX_NAME_LEN: usize = 200;

/// What a method does, from its SDK tag: `@readonly`, `@write`, `@send`, or
/// `@destructive` (deletes, overwrites and cancels).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    ToSchema,
    strum::EnumString,
    strum::IntoStaticStr,
    strum::EnumIter,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
#[schema(as = AgentPermissionKind)]
pub enum Kind {
    /// `@readonly`.
    Read,
    /// `@write`.
    Write,
    /// `@send`.
    Send,
    /// `@destructive`.
    Delete,
}

/// Whether an agent may call a method. Ordered from loosest to strictest, so
/// `max` is the stricter of two states and an agent may only move up.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    ToSchema,
    strum::EnumString,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
#[schema(as = AgentPermissionState)]
pub enum PermissionState {
    /// Runs without asking.
    Allow,
    /// Runs only after the person says yes.
    Ask,
    /// Never runs.
    Deny,
}

/// What a method nothing covers resolves to. One constant, so changing the
/// default later is one line.
pub const FALLBACK_STATE: PermissionState = PermissionState::Allow;

/// An SDK entity, as the kind table names it, e.g. `crm` or `agent_sessions`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String, example = "crm")]
pub struct EntityName(String);

/// A method as the program calls it, on its receiver: `tasks.create`,
/// `Task.rename`, `Document.access.grant`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String, example = "Task.rename")]
pub struct MethodKey(String);

/// A name that is not an entity name or method key.
/// It doesn't quote the name: names come from agents' programs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a valid {0}")]
pub struct InvalidName(pub &'static str);

/// `[a-z][a-z0-9_-]*`.
fn entity_name(input: &str) -> IResult<&str, &str> {
    recognize((
        take_while1(|c: char| c.is_ascii_lowercase()),
        take_while(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'),
    ))
    .parse(input)
}

/// `[A-Za-z][A-Za-z0-9]*`.
fn identifier(input: &str) -> IResult<&str, &str> {
    recognize((
        take_while1(|c: char| c.is_ascii_alphabetic()),
        take_while(|c: char| c.is_ascii_alphanumeric()),
    ))
    .parse(input)
}

/// An identifier followed by at least one `.identifier`.
fn method_key(input: &str) -> IResult<&str, &str> {
    recognize((identifier, many1(preceded(char('.'), identifier)))).parse(input)
}

/// `read | write | send | delete`.
fn kind(input: &str) -> IResult<&str, Kind> {
    map_res(
        alt((tag("read"), tag("write"), tag("send"), tag("delete"))),
        str::parse::<Kind>,
    )
    .parse(input)
}

/// Whole-input parse of `parser`, within [`MAX_NAME_LEN`].
fn parse_whole<'a, O>(
    input: &'a str,
    parser: impl Parser<&'a str, Output = O, Error = nom::error::Error<&'a str>>,
) -> Option<O> {
    if input.len() > MAX_NAME_LEN {
        return None;
    }
    all_consuming(parser)
        .parse(input)
        .finish()
        .ok()
        .map(|(_, out)| out)
}

impl EntityName {
    /// Parse an entity name.
    pub fn parse(value: &str) -> Result<Self, InvalidName> {
        parse_whole(value, entity_name)
            .map(|name| Self(name.to_owned()))
            .ok_or(InvalidName("SDK entity name"))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl MethodKey {
    /// Parse a method key.
    pub fn parse(value: &str) -> Result<Self, InvalidName> {
        parse_whole(value, method_key)
            .map(|key| Self(key.to_owned()))
            .ok_or(InvalidName("SDK method key"))
    }

    /// The key.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for EntityName {
    type Error = InvalidName;

    fn try_from(value: String) -> Result<Self, InvalidName> {
        Self::parse(&value)
    }
}

impl From<EntityName> for String {
    fn from(value: EntityName) -> Self {
        value.0
    }
}

impl TryFrom<String> for MethodKey {
    type Error = InvalidName;

    fn try_from(value: String) -> Result<Self, InvalidName> {
        Self::parse(&value)
    }
}

impl From<MethodKey> for String {
    fn from(value: MethodKey) -> Self {
        value.0
    }
}

impl std::fmt::Display for MethodKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a policy entry covers: every method of a kind, every method of one
/// entity and kind, or one method. On the wire `{ kind }`, `{ entity, kind }`
/// or `{ method }`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(untagged, try_from = "TargetFields")]
#[schema(as = AgentPermissionTarget)]
pub enum Target {
    /// Every method of `entity` whose kind is `kind`.
    #[schema(title = "EntityKindTarget")]
    EntityKind {
        /// The entity.
        entity: EntityName,
        /// The kind.
        kind: Kind,
    },
    /// Every method of `kind`.
    #[schema(title = "KindTarget")]
    Kind {
        /// The kind.
        kind: Kind,
    },
    /// One method.
    #[schema(title = "MethodTarget")]
    Method {
        /// The method.
        method: MethodKey,
    },
}

/// A target as it arrives: exactly one of the three shapes, and nothing else
/// (an untagged enum would quietly drop a stray `method` beside a `kind`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetFields {
    entity: Option<EntityName>,
    kind: Option<Kind>,
    method: Option<MethodKey>,
}

impl TryFrom<TargetFields> for Target {
    type Error = &'static str;

    fn try_from(fields: TargetFields) -> Result<Self, Self::Error> {
        match (fields.entity, fields.kind, fields.method) {
            (Some(entity), Some(kind), None) => Ok(Target::EntityKind { entity, kind }),
            (None, Some(kind), None) => Ok(Target::Kind { kind }),
            (None, None, Some(method)) => Ok(Target::Method { method }),
            _ => Err("a target is { kind }, { entity, kind } or { method }"),
        }
    }
}

/// The stored name of a [`Target`]'s shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum TargetType {
    /// [`Target::Kind`].
    Kind,
    /// [`Target::EntityKind`].
    EntityKind,
    /// [`Target::Method`].
    Method,
}

impl Target {
    /// The shape this target is stored under.
    pub fn target_type(&self) -> TargetType {
        match self {
            Target::Kind { .. } => TargetType::Kind,
            Target::EntityKind { .. } => TargetType::EntityKind,
            Target::Method { .. } => TargetType::Method,
        }
    }

    /// The stored key: `send`, `crm:read` or `Task.rename`.
    pub fn key(&self) -> String {
        match self {
            Target::Kind { kind } => <&str>::from(kind).to_owned(),
            Target::EntityKind { entity, kind } => {
                format!("{}:{}", entity.as_str(), <&str>::from(kind))
            }
            Target::Method { method } => method.as_str().to_owned(),
        }
    }

    /// The target stored as `target_type` and `key`, or `None` when they are
    /// not one.
    pub fn from_stored(target_type: TargetType, key: &str) -> Option<Target> {
        match target_type {
            TargetType::Kind => parse_whole(key, kind).map(|kind| Target::Kind { kind }),
            TargetType::EntityKind => {
                let entity_kind = (entity_name, preceded(char(':'), kind));
                parse_whole(key, entity_kind).map(|(entity, kind)| Target::EntityKind {
                    entity: EntityName(entity.to_owned()),
                    kind,
                })
            }
            TargetType::Method => parse_whole(key, method_key).map(|method| Target::Method {
                method: MethodKey(method.to_owned()),
            }),
        }
    }
}

/// Who set an entry.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    ToSchema,
    strum::EnumString,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
#[schema(as = AgentPermissionSetBy)]
pub enum SetBy {
    /// A person in their own session: may set anything.
    Person,
    /// An agent (or any credential that isn't a person's own session): may
    /// only tighten.
    Agent,
}

/// A policy's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(transparent)]
#[schema(value_type = String, format = Uuid)]
pub struct PolicyId(pub Uuid);

impl PolicyId {
    /// A fresh id (UUIDv7).
    pub fn generate() -> Self {
        Self(macro_uuid::generate_uuid_v7())
    }
}

impl std::fmt::Display for PolicyId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A stored entry of a policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentPermissionEntry)]
pub struct PolicyEntry {
    /// What it covers.
    pub target: Target,
    /// Its state.
    pub state: PermissionState,
    /// Who set it.
    pub set_by: SetBy,
    /// When it was last set.
    pub updated_at: DateTime<Utc>,
}

/// A stored entry of a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEntry {
    /// The method.
    pub method: MethodKey,
    /// Its state.
    pub state: PermissionState,
}

/// Which setting decided a method's state, most specific first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentPermissionMatch)]
pub enum MatchedLevel {
    /// The session's entry for the method ("allow in this session").
    Session,
    /// The policy's entry for the method.
    Method,
    /// The policy's entry for the method's entity and kind.
    EntityKind,
    /// The policy's entry for the method's kind.
    Kind,
    /// No entry: the constant [`FALLBACK_STATE`].
    Default,
    /// The SDK catalog has no such method: denied.
    UnknownMethod,
}

/// How one method resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentPermissionResolution)]
pub struct Resolution {
    /// The method as asked.
    pub method: String,
    /// Its state.
    pub state: PermissionState,
    /// Which setting decided it.
    pub matched: MatchedLevel,
}

/// What the catalog says about a method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MethodClass<'a> {
    /// Its entity.
    pub entity: &'a EntityName,
    /// Its kind.
    pub kind: Kind,
}

/// A method as the catalog lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentPermissionCatalogMethod)]
pub struct CatalogMethod {
    /// The method key.
    pub method: MethodKey,
    /// Its kind.
    pub kind: Kind,
    /// Its doc comment's first sentence.
    pub summary: String,
}

/// An entity and its methods, as the catalog lists them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentPermissionCatalogEntity)]
pub struct CatalogEntity {
    /// The entity.
    pub entity: EntityName,
    /// Its name for people.
    pub label: String,
    /// What it covers.
    pub description: String,
    /// Its methods.
    pub methods: Vec<CatalogMethod>,
}

/// The vocabulary policies are written in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentPermissionCatalog)]
pub struct CatalogView {
    /// Every kind, in order.
    pub kinds: Vec<Kind>,
    /// Every entity.
    pub entities: Vec<CatalogEntity>,
}

/// A policy and its entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentPermissionPolicy)]
pub struct PolicyView {
    /// The policy.
    pub policy_id: PolicyId,
    /// Its entries, ordered by target.
    pub entries: Vec<PolicyEntry>,
}

/// An agent's policy, for the person it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentPermissionAgentPolicy)]
pub struct AgentPolicyView {
    /// The agent.
    #[schema(value_type = String, format = Uuid)]
    pub agent_id: BotId,
    /// The policy it uses.
    pub policy_id: PolicyId,
    /// The policy's entries, ordered by target.
    pub entries: Vec<PolicyEntry>,
    /// The person's other agents on the same policy.
    #[schema(value_type = Vec<String>)]
    pub shared_with: Vec<BotId>,
    /// The agent this one follows: of the agents sharing the policy, the one
    /// on it longest, when that isn't this agent.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub follows_agent_id: Option<BotId>,
}

/// One entry to set.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = AgentPermissionEntryChange)]
pub struct EntrySet {
    /// What to set.
    pub target: Target,
    /// The new state.
    pub state: PermissionState,
}

/// Entries to set and to clear, applied together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = AgentPermissionEntryChanges)]
pub struct EntryChanges {
    /// Entries to set.
    #[serde(default)]
    pub set: Vec<EntrySet>,
    /// Targets whose entries to remove.
    #[serde(default)]
    pub clear: Vec<Target>,
}

/// The most entries one change may set and clear together.
pub const MAX_CHANGES: usize = 500;

/// The most methods one resolution or session answer may name.
pub const MAX_METHODS: usize = 1000;

/// Which policy an agent should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyChoice {
    /// Share another agent's policy, by reference.
    Follow(BotId),
    /// Use a policy of its own: a copy of the one it uses now, so switching
    /// loosens nothing.
    Own,
}

/// A write to a policy's entries, computed by the service under the store's
/// lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryWrite {
    /// Insert or replace the entry for `target`.
    Set {
        /// What to set.
        target: Target,
        /// The new state.
        state: PermissionState,
    },
    /// Remove the entry for `target`.
    Clear(Target),
}

/// The person (and session, if any) a resolution is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolveScope {
    /// The agent.
    pub agent: BotId,
    /// The session, whose entries outrank the policy.
    pub session: Option<AgentSessionId>,
}

/// Why a request was refused.
#[derive(Debug, thiserror::Error)]
pub enum PermissionError {
    /// No such policy for this person, or no such agent they can use.
    #[error("not found")]
    NotFound,
    /// Only a person in their own session may do this (loosen, clear, follow).
    #[error("only a person can make this change")]
    NeedsPerson,
    /// An agent's change would loosen these targets.
    #[error("an agent can only tighten permissions")]
    WouldLoosen(Vec<Target>),
    /// The catalog has no such entity or method.
    #[error("the SDK has no such entity or method")]
    UnknownTarget(Vec<Target>),
    /// The request itself is malformed (too many changes, a target both set
    /// and cleared, an agent following itself).
    #[error("{0}")]
    Invalid(String),
    /// Storage or another dependency failed.
    #[error("internal agent permissions error: {0:?}")]
    Internal(rootcause::Report),
}

impl From<rootcause::Report> for PermissionError {
    fn from(report: rootcause::Report) -> Self {
        PermissionError::Internal(report)
    }
}
