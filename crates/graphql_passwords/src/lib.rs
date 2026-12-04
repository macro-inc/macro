//! Typed GraphQL inbound adapter for the Passwords vault's **metadata**: items,
//! folders, human grants, favorites, credential-use pins and agent access
//! review, for the web app's normalized cache. Every resolver goes through the
//! `passwords` domain services, so rollout, membership, grants and the
//! session-only rule match the REST routes. Values (passwords, usernames,
//! notes, custom fields, card numbers, verification codes and seeds) have no
//! type here; they stay on the REST disclosure routes with `no-store`.
#![deny(missing_docs)]

mod context;
mod inputs;
mod mutation;
mod objects;
mod query;
mod subscription;

#[cfg(test)]
mod test;

pub use context::{PasswordsGraphqlContext, PasswordsViewer};
pub use inputs::{
    GraphqlPasswordAgentRequestDecision, GraphqlPasswordAgentRevokeScope, PasswordGrantInput,
    PasswordItemFilter,
};
pub use mutation::{GraphqlPasswordItemChange, PasswordFolderDeletion, PasswordsMutationRoot};
pub use objects::{
    GraphqlPasswordAgentAccessRequest, GraphqlPasswordAgentAccessRequestPage,
    GraphqlPasswordAgentAccessState, GraphqlPasswordAgentItemAccess, GraphqlPasswordCredentialUse,
    GraphqlPasswordFolder, GraphqlPasswordGrant, GraphqlPasswordItem, GraphqlPasswordItemPage,
    GraphqlPasswordVault,
};
pub use query::resolve_password_vault;
pub use subscription::{GraphqlPasswordVaultUpdate, PasswordVaultHints, PasswordsSubscriptionRoot};

use async_graphql::ErrorExtensions;
use passwords::domain::{agent::AgentError, models::Error};

/// An error with the `code` and `retryable` extensions the web reads.
pub(crate) fn coded(
    message: impl Into<String>,
    code: &'static str,
    retryable: bool,
) -> async_graphql::Error {
    async_graphql::Error::new(message.into()).extend_with(|_, extensions| {
        extensions.set("code", code);
        extensions.set("retryable", retryable);
    })
}

/// A rejected argument.
pub(crate) fn bad_input(message: impl Into<String>) -> async_graphql::Error {
    coded(message, "BAD_USER_INPUT", false)
}

/// Vault failures by fixed code; messages are the domain's fixed text, never
/// a provider's. Only contention and a dependency outage are retryable: a
/// committed write is never reported as one.
pub(crate) fn vault_error(error: Error) -> async_graphql::Error {
    let message = error.to_string();
    let (code, retryable) = match error {
        Error::NotFound => ("NOT_FOUND", false),
        Error::Forbidden => ("FORBIDDEN", false),
        Error::Invalid => ("BAD_USER_INPUT", false),
        Error::Conflict => ("VERSION_CONFLICT", false),
        Error::FolderMissing => ("FOLDER_MISSING", false),
        Error::Busy => ("VAULT_BUSY", true),
        Error::Unavailable => ("UNAVAILABLE", true),
        Error::NotProvisioned => ("VAULT_NOT_PROVISIONED", false),
        Error::SettingUp => ("VAULT_SETTING_UP", true),
        Error::SetupFailed => ("VAULT_SETUP_FAILED", false),
        Error::NeedsRecovery => ("VAULT_NEEDS_RECOVERY", false),
    };
    coded(message, code, retryable)
}

/// Agent review failures by fixed code.
pub(crate) fn agent_error(error: AgentError) -> async_graphql::Error {
    let message = error.to_string();
    let (code, retryable) = match error {
        AgentError::NotFound => ("NOT_FOUND", false),
        AgentError::Forbidden | AgentError::NotGranted | AgentError::Pending => {
            ("FORBIDDEN", false)
        }
        AgentError::InvalidAgent
        | AgentError::InvalidSessionAttribution
        | AgentError::Invalid
        | AgentError::UnsupportedKind
        | AgentError::FieldNotSet
        | AgentError::CredentialUseRequired => ("BAD_USER_INPUT", false),
        AgentError::Conflict => ("VERSION_CONFLICT", false),
        AgentError::Busy => ("VAULT_BUSY", true),
        AgentError::RateLimited { .. } | AgentError::Unavailable => ("UNAVAILABLE", true),
        AgentError::NotProvisioned => ("VAULT_NOT_PROVISIONED", false),
        AgentError::SettingUp => ("VAULT_SETTING_UP", true),
        AgentError::SetupFailed => ("VAULT_SETUP_FAILED", false),
        AgentError::NeedsRecovery => ("VAULT_NEEDS_RECOVERY", false),
    };
    coded(message, code, retryable)
}
