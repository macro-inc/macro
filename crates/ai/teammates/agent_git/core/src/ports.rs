//! Ports of the agent git domain.

use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::jobs::{IndexOutcome, IndexedJob, JobListing};
use crate::migrations::service::BrainMigrationError;
use crate::migrations::{
    IndexedMigration, ManifestListing, MigrationIndexOutcome, MigrationNumber,
};
use crate::models::{
    AgentGitError, AgentRepo, AuthorizedRepo, CreatedRepo, GitCredential, GitHold, GitRequest,
    GitResponse, MintedCloneToken, RepoToken, RepoTokenHash, StoredCloneToken,
};
use crate::profile::ProfileChange;
use crate::template::{PersonaSeed, RenderedFile};
use crate::voice::{VoiceConfig, VoiceModel};

/// Repo rows (`agent_repos`).
pub trait RepoRepository: Send + Sync + 'static {
    /// Adapter error.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Holds a repo's lock until dropped.
    type Lock: Send + 'static;

    /// Wait for the repo's lock, held across every replica of the service
    /// until the guard drops. Management and pushes take it, so a push and a
    /// delete never interleave.
    fn lock_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Self::Lock, Self::Err>> + Send;

    /// The repo's lock if it is free now, without waiting: a push that finds
    /// it held is answered busy, so git retries and no connection waits.
    fn try_lock_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<Self::Lock>, Self::Err>> + Send;

    /// The agent's repo row.
    fn find_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<AgentRepo>, Self::Err>> + Send;

    /// Insert the row, or replace its token when it exists for the same team.
    /// Returns `false` (and changes nothing) when it exists for another team.
    fn upsert_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        token_hash: &RepoTokenHash,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Insert a missing row without replacing any existing team's token.
    fn insert_repo_if_missing(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        token_hash: &RepoTokenHash,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Record an accepted push and the size measured before it.
    fn record_push(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        size_bytes: u64,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Delete the row; missing rows are fine.
    fn delete_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Record a minted clone token (its digest), who minted it and when it
    /// expires. The rows are the tokens' audit trail.
    fn insert_clone_token(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        token_hash: &RepoTokenHash,
        minted_by: &MacroUserIdStr<'_>,
        expires_at: chrono::DateTime<chrono::Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// The clone token with this digest, spent or not.
    fn find_clone_token(
        &self,
        token_hash: &RepoTokenHash,
    ) -> impl Future<Output = Result<Option<StoredCloneToken>, Self::Err>> + Send;

    /// Spend the token if it is unspent, unexpired and for this repo; `false`
    /// when it was not. Atomic: of two requests racing, one spends it.
    fn spend_clone_token(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        token_hash: &RepoTokenHash,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// The repo's indexed jobs: each job id with the job file's blob it was read from.
    fn indexed_jobs(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<(String, String)>, Self::Err>> + Send;

    /// Write these jobs' rows, replacing any for the same job, and delete
    /// the rows of `removed`, in one transaction.
    fn replace_indexed_jobs(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        jobs: &[IndexedJob],
        removed: &[String],
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// Bare repos on disk.
pub trait RepoStore: Send + Sync + 'static {
    /// Adapter error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Create the bare repo with `files` as its initial commit. A repo that
    /// already exists is left as is. `true` when this call created it.
    fn create_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        files: &[RenderedFile],
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Delete the bare repo; a missing repo is fine.
    fn delete_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Bytes the bare repo occupies.
    fn repo_size_bytes(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<u64, Self::Err>> + Send;

    /// The contents of `path` on `main`; `None` when it is not a file there.
    fn read_file(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        path: &str,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, Self::Err>> + Send;

    /// The job files on `main` (`.jobs/*.md`) and the commit read;
    /// `None` when there is no `main` yet.
    fn job_files(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<JobListing>, Self::Err>> + Send;

    /// A blob's contents, by its id.
    fn read_blob(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        blob_sha: &str,
    ) -> impl Future<Output = Result<Vec<u8>, Self::Err>> + Send;

    /// Commit `contents` to `path` on `main` as Macro, keeping every other
    /// file and any concurrent push. Unchanged contents commit nothing.
    fn commit_file(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        path: &str,
        contents: &[u8],
        message: &str,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// Team roles.
pub trait TeamAdmins: Send + Sync + 'static {
    /// Adapter error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Whether the user is an admin or owner of the team.
    fn is_team_admin(
        &self,
        team_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// Per-repo push budget, shared by every replica of the service.
pub trait PushRateLimiter: Send + Sync + 'static {
    /// Adapter error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Take one push from the repo's budget; `false` when it is spent.
    fn try_acquire_push(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// Serves smart-HTTP requests against a bare repo.
pub trait GitBackend: Send + Sync + 'static {
    /// Adapter error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Run the request against the authorized repo, keeping `hold` until
    /// its process ends.
    fn serve(
        &self,
        repo: &AuthorizedRepo,
        request: GitRequest,
        hold: GitHold,
    ) -> impl Future<Output = Result<GitResponse, Self::Err>> + Send;
}

/// The speech provider's Aura-2 voice catalog, used to assign a random call
/// voice when a new repo's invite names none.
pub trait VoiceCatalog: Send + Sync + 'static {
    /// Adapter error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Every Aura-2 voice currently offered by the provider.
    fn available_voices(&self) -> impl Future<Output = Result<Vec<VoiceModel>, Self::Err>> + Send;
}

/// A [`VoiceCatalog`] with no voices (for setups and tests without a speech
/// provider): leaves `config/voice.json` absent when an invite names none.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoVoiceCatalog;

impl VoiceCatalog for NoVoiceCatalog {
    type Err = std::convert::Infallible;

    async fn available_voices(&self) -> Result<Vec<VoiceModel>, Self::Err> {
        Ok(Vec::new())
    }
}

/// The use cases inbound adapters drive.
pub trait AgentGitService: Send + Sync + 'static {
    /// Create the agent's repo and mint its token. Repeating it for the same
    /// team keeps the repo and replaces the token, so a retry after a lost
    /// response still ends with one working token.
    fn create_repo(
        &self,
        agent_user_id: MacroUserIdStr<'static>,
        team_id: Uuid,
        seed: &PersonaSeed,
    ) -> impl Future<Output = Result<CreatedRepo, AgentGitError>> + Send;

    /// Recreate a missing repo using the original bootstrap token. An existing
    /// row must belong to this team and match that token; never rotate it.
    fn ensure_repo(
        &self,
        agent_user_id: MacroUserIdStr<'static>,
        team_id: Uuid,
        seed: &PersonaSeed,
        token: RepoToken,
    ) -> impl Future<Output = Result<CreatedRepo, AgentGitError>> + Send;

    /// Delete the agent's repo and its row. Idempotent.
    fn delete_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), AgentGitError>> + Send;

    /// The voice committed on `main`, for a caller that already authorized
    /// `team_id`. A missing or unreadable `config/voice.json` is
    /// [`AgentGitError::NoVoice`].
    fn voice(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> impl Future<Output = Result<VoiceConfig, AgentGitError>> + Send;

    /// Commit a voice to `main` for a caller that already authorized
    /// `team_id`. Saving the current voice again commits nothing.
    fn set_voice(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        voice: &VoiceConfig,
    ) -> impl Future<Output = Result<(), AgentGitError>> + Send;

    /// Commit a team admin's rename or job description change to `main`
    /// (`agent.json`'s `name`, `config/persona.json`'s `jobDescription`),
    /// keeping every other key, for a caller that already authorized
    /// `team_id`. Saving the current values again commits nothing.
    fn set_profile(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        change: &ProfileChange,
    ) -> impl Future<Output = Result<(), AgentGitError>> + Send;

    /// Bring the repo's job index level with the job files on its `main`.
    /// Run after each push; any pass heals what an earlier one missed.
    fn index_jobs(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<IndexOutcome, AgentGitError>> + Send;

    /// Mint a clone token for a team admin or owner of the repo's team: read
    /// only, this repo only, for [`crate::models::CLONE_TOKEN_TTL`],
    /// spent by the clone's upload-pack. Anyone else, a missing repo and the
    /// rollout off all get [`AgentGitError::NotFound`].
    fn mint_clone_token(
        &self,
        minted_by: &MacroUserIdStr<'_>,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<MintedCloneToken, AgentGitError>> + Send;

    /// Authorize the credential for the request's endpoint, enforce the
    /// limits, and serve it.
    fn serve_git(
        &self,
        credential: GitCredential,
        agent_user_id: &MacroUserIdStr<'_>,
        request: GitRequest,
    ) -> impl Future<Output = Result<GitResponse, AgentGitError>> + Send;
}

/// Brain migration rows (`teammate_repo_migration`) and the repo lock that
/// serializes indexing with pushes.
pub trait MigrationRecords: Send + Sync + 'static {
    /// Adapter error.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Holds a repo's lock until dropped.
    type Lock: Send + 'static;

    /// Wait for the repo's lock, the one pushes and management take.
    fn lock_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Self::Lock, Self::Err>> + Send;

    /// Whether the agent has a repo row.
    fn repo_exists(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// The repo's rows.
    fn migrations(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<IndexedMigration>, Self::Err>> + Send;

    /// Write these rows, replacing any for the same migration, and delete
    /// the rows of `removed`, in one transaction.
    fn replace_migrations(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        rows: &[IndexedMigration],
        removed: &[MigrationNumber],
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Up to `limit` agents with a repo that haven't answered `number`.
    fn unanswered(
        &self,
        number: MigrationNumber,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;
}

/// The migration records in the bare repos.
pub trait MigrationStore: Send + Sync + 'static {
    /// Adapter error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The records on `main` (`.migrations/<NN>/MIGRATION.md`) and the
    /// commit read; `None` when there is no `main` yet.
    fn migration_manifests(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ManifestListing>, Self::Err>> + Send;

    /// A blob's contents, by its id.
    fn read_blob(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        blob_sha: &str,
    ) -> impl Future<Output = Result<Vec<u8>, Self::Err>> + Send;
}

/// The brain migration use cases inbound adapters drive.
pub trait BrainMigrations: Send + Sync + 'static {
    /// One brain's answers.
    fn status(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<IndexedMigration>, BrainMigrationError>> + Send;

    /// Bring the repo's rows level with the records on its `main`. Run
    /// after each push; any pass heals what an earlier one missed.
    fn index(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<MigrationIndexOutcome, BrainMigrationError>> + Send;

    /// Up to `limit` agents that haven't answered `number`.
    fn unanswered(
        &self,
        number: MigrationNumber,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, BrainMigrationError>> + Send;
}
