//! The internal API's types: what callers pass and get back. They are this
//! crate's own (a client crate depends on no domain crate); the harness maps
//! them to its domains', which validate what only they know (a voice model's
//! shape, a repo token's format).

use uuid::Uuid;
use zeroize::Zeroizing;

pub use macro_user_id::user_id::MacroUserIdStr;
pub use model_owner::Owner;

/// A repo token: the HTTP Basic password an agent clones and pushes its
/// repo with. A secret: `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct RepoToken(Zeroizing<String>);

/// A repo token that is empty.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("a repo token is never empty")]
pub struct EmptyRepoToken;

impl RepoToken {
    /// `token`, unless it is empty. Its format is the harness's to check.
    pub fn new(token: impl Into<String>) -> Result<Self, EmptyRepoToken> {
        let token = Zeroizing::new(token.into());
        if token.is_empty() {
            return Err(EmptyRepoToken);
        }
        Ok(Self(token))
    }

    /// The secret, only to authenticate with it or hand it on.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for RepoToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("RepoToken(redacted)")
    }
}

/// Who an agent is, written into its repo when the repo is created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonaSeed {
    /// The creating admin: the agent's owner.
    pub creator_id: Option<MacroUserIdStr<'static>>,
    /// Display name.
    pub name: String,
    /// What the agent is responsible for.
    pub job_description: String,
    /// How the agent behaves and talks.
    pub personality: String,
    /// The Aura-2 voice model chosen at invite (`aura-2-thalia-en`); `None`
    /// keeps the template's default.
    pub voice: Option<String>,
}

/// The agent and team a repo call is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRepo {
    /// The agent's Macro user.
    pub agent_user_id: MacroUserIdStr<'static>,
    /// The agent's team, already authorized by the caller.
    pub team_id: Uuid,
}

/// A team admin's change to what the agent is called or does; at least one
/// field is set.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProfileChange {
    /// The agent's new display name.
    pub name: Option<String>,
    /// What the agent is now responsible for; may be empty.
    pub job_description: Option<String>,
}

/// Whether a profile change reached the agent's repo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileCommit {
    /// Committed (or already there).
    Committed,
    /// The agent has no repo yet: the seed it is created from must carry
    /// the change.
    NoRepo,
}

/// What an owner-checked purge did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurgeOutcome {
    /// The entity is gone, including when it already was.
    Purged,
    /// Another owner holds it; nothing was deleted.
    OwnedElsewhere,
}
