//! Ports of the agent git domain.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::domain::jobs::{DigestListing, IndexOutcome, IndexedJob};
use crate::domain::migrations::service::{
    AskOutcome, BrainMigrationError, CatalogEntry, WakeOutcome,
};
use crate::domain::migrations::{
    IndexedMigration, ManifestListing, MigrationIndexOutcome, MigrationNumber,
};
use crate::domain::models::{
    AgentGitError, AgentRepo, AuthorizedRepo, CreatedRepo, GitCredential, GitHold, GitRequest,
    GitResponse, RepoToken, RepoTokenHash,
};
use crate::domain::template::{PersonaSeed, RenderedFile};
use crate::domain::voice::VoiceConfig;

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

    /// The repo's indexed jobs: each job id with the digest blob it was read from.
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

    /// The job digests on `main` (`state/jobs/*.json`) and the commit read;
    /// `None` when there is no `main` yet.
    fn job_digests(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<DigestListing>, Self::Err>> + Send;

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

    /// Bring the repo's job index level with the digests on its `main`.
    /// Run after each push; any pass heals what an earlier one missed.
    fn index_jobs(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<IndexOutcome, AgentGitError>> + Send;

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
/// serializes asking, indexing and pushes.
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

    /// Up to `limit` agents with a repo that were never asked for `number`.
    fn unasked(
        &self,
        number: MigrationNumber,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;

    /// Up to `limit` agents still `requested` for `number`, last asked
    /// before `asked_before`.
    fn waiting(
        &self,
        number: MigrationNumber,
        asked_before: DateTime<Utc>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;
}

/// The migration files in the bare repos.
pub trait MigrationStore: Send + Sync + 'static {
    /// Adapter error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The manifests on `main` (`.migrations/<NN>/MIGRATION.md`) and the
    /// commit read; `None` when there is no `main` yet.
    fn migration_manifests(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ManifestListing>, Self::Err>> + Send;

    /// The contents of `path` on `main`; `None` when it is not a file there.
    fn read_file(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        path: &str,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, Self::Err>> + Send;

    /// A blob's contents, by its id.
    fn read_blob(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        blob_sha: &str,
    ) -> impl Future<Output = Result<Vec<u8>, Self::Err>> + Send;

    /// Commit these files (path, contents) to `main` as Macro in one commit,
    /// keeping every other file and any concurrent push. Returns the new
    /// commit, or `None` when every file already had these contents.
    fn commit_files(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        files: &[(String, Vec<u8>)],
        message: &str,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;
}

/// Wakes the computer that runs an agent teammate, so it hears of a request
/// now rather than at its next wake.
pub trait TeammateWake: Send + Sync + 'static {
    /// Adapter error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Ask for the agent's computer to wake.
    fn wake(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<WakeOutcome, Self::Err>> + Send;
}

/// The brain migration use cases inbound adapters drive.
pub trait BrainMigrations: Send + Sync + 'static {
    /// The migrations this build can ask for.
    fn catalog(&self) -> Vec<CatalogEntry>;

    /// One brain's rows.
    fn status(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<IndexedMigration>, BrainMigrationError>> + Send;

    /// Ask the teammate to run `number`: commit it into its repo, record it,
    /// and wake its computer. A migration already in the repo is left as is.
    fn request(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        number: MigrationNumber,
    ) -> impl Future<Output = Result<AskOutcome, BrainMigrationError>> + Send;

    /// Ask again, while the teammate hasn't answered: a new `requested_at`.
    fn remind(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        number: MigrationNumber,
    ) -> impl Future<Output = Result<AskOutcome, BrainMigrationError>> + Send;

    /// Bring the repo's rows level with the manifests on its `main`. Run
    /// after each push; any pass heals what an earlier one missed.
    fn index(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<MigrationIndexOutcome, BrainMigrationError>> + Send;

    /// Up to `limit` agents never asked for `number`.
    fn unasked(
        &self,
        number: MigrationNumber,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, BrainMigrationError>> + Send;

    /// Up to `limit` agents still `requested` for `number`, asked longer ago
    /// than `older_than`.
    fn waiting(
        &self,
        number: MigrationNumber,
        older_than: chrono::Duration,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, BrainMigrationError>> + Send;
}
