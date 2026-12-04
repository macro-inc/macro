//! Request data the composition root supplies.

use std::sync::Arc;

use passwords::domain::{
    agent::service::AgentVaultService, models::Actor, service::PasswordService,
};

/// The vault's domain services, shared by every request. Every resolver goes
/// through them, so GraphQL keeps REST's admission and authorization.
#[derive(Clone)]
pub struct PasswordsGraphqlContext {
    /// Human vault use cases: membership, rollout, grants, folders.
    pub vault: Arc<PasswordService>,
    /// Human review of agent access.
    pub agents: Arc<AgentVaultService>,
}

/// The request's vault actor: present only for a person's own session
/// (`CredentialOrigin::Session`), as the REST routes require. API keys, SDK
/// and program tokens, bots and internal services get no vault.
#[derive(Clone)]
pub struct PasswordsViewer(pub Option<Actor>);
