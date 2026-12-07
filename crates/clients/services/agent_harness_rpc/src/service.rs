//! The internal API as Rust traits: what the harness implements (served by
//! [`crate::server`]) and what the client implements
//! ([`crate::client::HarnessRpcClient`]). One trait per gRPC service.

use std::future::Future;

use uuid::Uuid;

use crate::api::{
    AgentRepo, MacroUserIdStr, Owner, PersonaSeed, ProfileChange, ProfileCommit, PurgeOutcome,
    RepoToken,
};
use crate::errors::CallError;

/// Agent teammates' workspace repos. Every call is safe to repeat.
pub trait AgentRepos: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// Create the agent's repo and mint its token, or re-key it for the
    /// same team: a retry after a lost answer still ends with one working
    /// token, the one answered. `TeamMismatch` when the repo is another
    /// team's, `MissingCreator` when the seed names no owner.
    fn create_repo(
        &self,
        repo: AgentRepo,
        seed: PersonaSeed,
    ) -> impl Future<Output = Result<RepoToken, Self::Error>> + Send;

    /// Recreate a missing repo under `token`, the one it was created with;
    /// never replaces a live token. `InvalidToken` when the repo exists
    /// under another.
    fn ensure_repo(
        &self,
        repo: AgentRepo,
        seed: PersonaSeed,
        token: RepoToken,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Delete the agent's repo. Succeeds when there is none.
    fn delete_repo(
        &self,
        agent_user_id: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// The Aura-2 model committed in the repo; `None` when there is no repo
    /// or it has no valid `config/voice.json`.
    fn voice(
        &self,
        repo: AgentRepo,
    ) -> impl Future<Output = Result<Option<String>, Self::Error>> + Send;

    /// Commit the Aura-2 `model` as the agent's voice. Saving the current
    /// voice again commits nothing.
    fn set_voice(
        &self,
        repo: AgentRepo,
        model: String,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Commit a rename or job description change, keeping every other key.
    /// Saving the current values again commits nothing.
    fn set_profile(
        &self,
        repo: AgentRepo,
        change: ProfileChange,
    ) -> impl Future<Output = Result<ProfileCommit, Self::Error>> + Send;
}

/// Removal of what the harness holds for an owner that is going away. Every
/// call converges, so a caller retries a failed one.
pub trait OwnedEntities: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// Delete agent session `id` if `owner` holds it.
    fn purge_owned_agent_session(
        &self,
        id: Uuid,
        owner: Owner,
    ) -> impl Future<Output = Result<PurgeOutcome, Self::Error>> + Send;

    /// Delete scheduled action `id` if `owner` holds it.
    fn purge_owned_scheduled_action(
        &self,
        id: Uuid,
        owner: Owner,
    ) -> impl Future<Output = Result<PurgeOutcome, Self::Error>> + Send;

    /// Delete every agent session `user` owns.
    fn delete_user_agent_sessions(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Delete every scheduled action `user` owns.
    fn delete_user_scheduled_actions(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Remove and revoke every connected app `agent` holds. An agent holding
    /// none succeeds; a user who is not an agent is `NotAnAgent`.
    fn remove_agent_connections(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
}
