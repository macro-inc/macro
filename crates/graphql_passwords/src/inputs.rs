//! Mutation and filter inputs. None carries a value: a write with a secret
//! (save, verification-code seed, import) stays on REST, because the web's
//! mutation queue keeps queued variables on the device.

use async_graphql::{ID, InputObject};

use crate::objects::{
    GraphqlPasswordGranteeKind, GraphqlPasswordItemKind, GraphqlPasswordPermission,
};

/// Which items a page holds.
#[derive(InputObject, Default)]
pub struct PasswordItemFilter {
    /// Name and URL search, at most 200 bytes; ranked when present.
    pub search: Option<String>,
    /// Only items filed in this folder or one under it.
    pub folder_id: Option<ID>,
    /// Only these templates.
    pub kinds: Option<Vec<GraphqlPasswordItemKind>>,
    /// Only the viewer's starred items.
    pub favorites_only: Option<bool>,
    /// Only items the viewer may grant this agent (by account id): those they
    /// manage, when the team admits the agent now. No items otherwise.
    pub grantable_to_agent: Option<ID>,
}

/// One grant to set when sharing.
#[derive(InputObject)]
pub struct PasswordGrantInput {
    /// A person or the team.
    pub kind: GraphqlPasswordGranteeKind,
    /// The person's Macro user id, or the vault's team id.
    pub grantee_id: ID,
    /// What it allows.
    pub permission: GraphqlPasswordPermission,
}

/// A reviewer's answer to an agent's request.
#[derive(async_graphql::Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "PasswordAgentRequestDecision")]
pub enum GraphqlPasswordAgentRequestDecision {
    /// Approve with view access.
    View,
    /// Approve with edit access.
    Edit,
    /// Refuse.
    Deny,
}

/// What a revocation takes back.
#[derive(async_graphql::Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "PasswordAgentRevokeScope")]
pub enum GraphqlPasswordAgentRevokeScope {
    /// Standing approval only.
    Approval,
    /// The agent's grant and its approval.
    GrantAndApproval,
}
