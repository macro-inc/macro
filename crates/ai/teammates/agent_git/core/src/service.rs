//! The agent git domain service.

use std::collections::{HashMap, HashSet};

use agent_credentials::AgentCreators;
use feature_flags_core::FeatureFlags;
use futures::StreamExt;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::git_slots::GitSlots;
use crate::jobs::{IndexOutcome, index_row};
use crate::models::{
    AgentGitError, AuthorizedRepo, CLONE_TOKEN_TTL, CloneToken, CreatedRepo, GitAccess, GitBody,
    GitCredential, GitEndpoint, GitHold, GitRequest, GitResponse, GitService, MintedCloneToken,
    PushFinished, RepoLimits, RepoToken,
};
use crate::ports::{
    AgentGitService, GitBackend, PushRateLimiter, RepoRepository, RepoStore, TeamAdmins,
    VoiceCatalog,
};
use crate::profile::{
    JOB_COMMIT_MESSAGE, ProfileChange, RENAME_COMMIT_MESSAGE, persona_with_job, renamed_settings,
};
use crate::template::{
    PERSONA_PATH, PersonaSeed, RenderError, RenderedFile, SETTINGS_PATH, WorkspaceTemplate,
};
use crate::voice::{VOICE_PATH, VoiceConfig, choose_default_voice};

/// Chooses an index in `0..len` (for `len > 0`) when assigning a random call
/// voice; injectable for deterministic tests.
type VoiceIndexPicker = Box<dyn Fn(usize) -> usize + Send + Sync>;

/// The adapters [`AgentGitServiceImpl`] runs on.
pub struct AgentGitAdapters<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices> {
    /// Repo rows.
    pub repos: Repos,
    /// Bare repos on disk.
    pub store: Store,
    /// Team roles.
    pub admins: Admins,
    /// Push budget.
    pub limiter: Limiter,
    /// Smart-HTTP backend.
    pub backend: Backend,
    /// Who invited each agent: the rollout is its creator's.
    pub creators: Creators,
    /// The agent teammates rollout, checked for the repo's agent's creator on
    /// every clone and push. None, or a failed load, refuses (fail closed).
    pub flags: Option<Flags>,
    /// Provider voice catalog, consulted when a new repo's invite names no
    /// call voice.
    pub voices: Voices,
}

/// Implements [`AgentGitService`].
pub struct AgentGitServiceImpl<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices> {
    adapters: AgentGitAdapters<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices>,
    limits: RepoLimits,
    template: WorkspaceTemplate,
    slots: GitSlots,
    pick_voice_index: VoiceIndexPicker,
}

impl<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices>
    AgentGitServiceImpl<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices>
{
    /// Build the service.
    pub fn new(
        adapters: AgentGitAdapters<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices>,
        limits: RepoLimits,
        template: WorkspaceTemplate,
    ) -> Self {
        Self {
            adapters,
            slots: GitSlots::new(limits.git),
            limits,
            template,
            pick_voice_index: Box::new(|len| rand::random_range(0..len)),
        }
    }

    /// Replace the index selector used when assigning a random call voice
    /// (for deterministic tests).
    pub fn with_voice_index_picker(
        mut self,
        picker: impl Fn(usize) -> usize + Send + Sync + 'static,
    ) -> Self {
        self.pick_voice_index = Box::new(picker);
        self
    }
}

/// Message of the commit a voice change makes.
const VOICE_COMMIT_MESSAGE: &str = "Set call voice";

impl<Repos: RepoRepository, Store, Admins, Limiter, Backend, Creators, Flags, Voices>
    AgentGitServiceImpl<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices>
{
    /// The agent's repo row, which must belong to `team_id`.
    async fn team_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> Result<(), AgentGitError> {
        let repo = self
            .adapters
            .repos
            .find_repo(agent_user_id)
            .await
            .map_err(internal)?
            .ok_or(AgentGitError::NotFound)?;

        if repo.team_id != team_id {
            return Err(AgentGitError::TeamMismatch);
        }

        Ok(())
    }
}

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> AgentGitError {
    AgentGitError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// A seed without a creator is the caller's mistake; other render failures
/// are the template's.
fn render_error(error: RenderError) -> AgentGitError {
    match error {
        RenderError::MissingCreator => AgentGitError::MissingCreator,
        other => internal(other),
    }
}

/// Fail the body once it carries more than `limit` bytes: a push may not
/// overshoot the size cap, nor a fetch's negotiation its own.
fn limit_body(body: GitBody, limit: u64, message: &'static str) -> GitBody {
    let mut received: u64 = 0;

    Box::pin(body.map(move |chunk| {
        let chunk = chunk?;
        received = received.saturating_add(chunk.len() as u64);

        if received > limit {
            return Err(std::io::Error::other(message));
        }

        Ok(chunk)
    }))
}

impl<Repos, Store, Admins, Limiter, Backend, Creators: AgentCreators, Flags: FeatureFlags, Voices>
    AgentGitServiceImpl<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices>
{
    async fn rollout_on(&self, agent_user_id: &MacroUserIdStr<'_>) -> bool {
        agent_credentials::agent_teammates_enabled(
            &self.adapters.creators,
            self.adapters.flags.as_ref(),
            agent_user_id,
        )
        .await
    }
}

impl<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices: VoiceCatalog>
    AgentGitServiceImpl<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices>
{
    /// Render the starter workspace for `seed`, assigning a random voice from
    /// the catalog when the invite named none. A catalog outage warns and
    /// leaves `config/voice.json` absent rather than failing repo creation.
    async fn render_seed(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        seed: &PersonaSeed,
    ) -> Result<Vec<RenderedFile>, AgentGitError> {
        if seed.creator_id.is_none() {
            return Err(AgentGitError::MissingCreator);
        }

        if seed.voice.is_some() {
            return self
                .template
                .render(agent_user_id, seed)
                .map_err(render_error);
        }

        let voice = match self.adapters.voices.available_voices().await {
            Ok(catalog) => choose_default_voice(&catalog, &*self.pick_voice_index),
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    "could not load voice catalog; leaving default call voice unset"
                );
                None
            }
        };

        let mut seeded = seed.clone();
        seeded.voice = voice;
        self.template
            .render(agent_user_id, &seeded)
            .map_err(render_error)
    }
}

impl<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices> AgentGitService
    for AgentGitServiceImpl<Repos, Store, Admins, Limiter, Backend, Creators, Flags, Voices>
where
    Repos: RepoRepository,
    Store: RepoStore,
    Admins: TeamAdmins,
    Limiter: PushRateLimiter,
    Backend: GitBackend,
    Creators: AgentCreators + 'static,
    Flags: FeatureFlags + 'static,
    Voices: VoiceCatalog,
{
    #[tracing::instrument(name = "agent_git.create_repo", skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), %team_id), err)]
    async fn create_repo(
        &self,
        agent_user_id: MacroUserIdStr<'static>,
        team_id: Uuid,
        seed: &PersonaSeed,
    ) -> Result<CreatedRepo, AgentGitError> {
        // Every replica serializes management of a repo, across the
        // filesystem and database, so recovery cannot publish a repo after
        // deletion finishes.
        let _lock = self
            .adapters
            .repos
            .lock_repo(&agent_user_id)
            .await
            .map_err(internal)?;
        let existing = self
            .adapters
            .repos
            .find_repo(&agent_user_id)
            .await
            .map_err(internal)?;

        if existing.is_some_and(|repo| repo.team_id != team_id) {
            return Err(AgentGitError::TeamMismatch);
        }

        let files = self.render_seed(&agent_user_id, seed).await?;
        let created = self
            .adapters
            .store
            .create_repo(&agent_user_id, &files)
            .await
            .map_err(internal)?;

        let token = RepoToken::generate();
        let stored = match self
            .adapters
            .repos
            .upsert_repo(&agent_user_id, team_id, &token.hash())
            .await
        {
            Ok(stored) => stored,
            Err(error) => {
                // Still under the lock: a directory this call made has no
                // row and nothing else refers to it, so it goes.
                if created {
                    self.adapters
                        .store
                        .delete_repo(&agent_user_id)
                        .await
                        .map_err(internal)?;
                }
                return Err(internal(error));
            }
        };

        if !stored {
            return Err(AgentGitError::TeamMismatch);
        }

        Ok(CreatedRepo {
            agent_user_id,
            token,
        })
    }

    #[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), %team_id), err)]
    async fn ensure_repo(
        &self,
        agent_user_id: MacroUserIdStr<'static>,
        team_id: Uuid,
        seed: &PersonaSeed,
        token: RepoToken,
    ) -> Result<CreatedRepo, AgentGitError> {
        let _lock = self
            .adapters
            .repos
            .lock_repo(&agent_user_id)
            .await
            .map_err(internal)?;
        // The database uniqueness constraint arbitrates concurrent recovery.
        // Never use upsert_repo here: it intentionally rotates live tokens.
        self.adapters
            .repos
            .insert_repo_if_missing(&agent_user_id, team_id, &token.hash())
            .await
            .map_err(internal)?;
        let repo = self
            .adapters
            .repos
            .find_repo(&agent_user_id)
            .await
            .map_err(internal)?
            .ok_or(AgentGitError::NotFound)?;
        if repo.team_id != team_id {
            return Err(AgentGitError::TeamMismatch);
        }
        if !repo.token_hash.matches(&token.hash()) {
            return Err(AgentGitError::InvalidToken);
        }
        let files = self.render_seed(&agent_user_id, seed).await?;
        self.adapters
            .store
            .create_repo(&agent_user_id, &files)
            .await
            .map_err(internal)?;
        Ok(CreatedRepo {
            agent_user_id,
            token,
        })
    }

    async fn delete_repo(&self, agent_user_id: &MacroUserIdStr<'_>) -> Result<(), AgentGitError> {
        let _lock = self
            .adapters
            .repos
            .lock_repo(agent_user_id)
            .await
            .map_err(internal)?;
        // Directory first: a failure leaves the row, so a retry finds the repo.
        self.adapters
            .store
            .delete_repo(agent_user_id)
            .await
            .map_err(internal)?;

        self.adapters
            .repos
            .delete_repo(agent_user_id)
            .await
            .map_err(internal)
    }

    #[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), %team_id), err)]
    async fn voice(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> Result<VoiceConfig, AgentGitError> {
        self.team_repo(agent_user_id, team_id).await?;
        let contents = self
            .adapters
            .store
            .read_file(agent_user_id, VOICE_PATH)
            .await
            .map_err(internal)?
            .ok_or(AgentGitError::NoVoice)?;

        // The agent owns its repo and may have written anything there.
        serde_json::from_slice(&contents).map_err(|_| AgentGitError::NoVoice)
    }

    #[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), %team_id, voice = %voice.model), err)]
    async fn set_voice(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        voice: &VoiceConfig,
    ) -> Result<(), AgentGitError> {
        // Serialized with delete and pushes on every replica, so a voice
        // change never revives a repo.
        let _lock = self
            .adapters
            .repos
            .lock_repo(agent_user_id)
            .await
            .map_err(internal)?;
        self.team_repo(agent_user_id, team_id).await?;
        let contents = voice.to_file_contents().map_err(internal)?;

        self.adapters
            .store
            .commit_file(
                agent_user_id,
                VOICE_PATH,
                contents.as_bytes(),
                VOICE_COMMIT_MESSAGE,
            )
            .await
            .map_err(internal)
    }

    #[tracing::instrument(name = "agent_git.profile.set", skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), %team_id, rename = change.name.is_some(), job_description = change.job_description.is_some()), err)]
    async fn set_profile(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        change: &ProfileChange,
    ) -> Result<(), AgentGitError> {
        // Serialized with delete, pushes and voice changes on every replica,
        // so an edit never revives a repo. Each file is read and written back
        // with one key changed; a push between the two may be overwritten in
        // that file, which an admin's edit is meant to win anyway.
        let _lock = self
            .adapters
            .repos
            .lock_repo(agent_user_id)
            .await
            .map_err(internal)?;
        self.team_repo(agent_user_id, team_id).await?;

        if let Some(name) = &change.name {
            let settings = self
                .adapters
                .store
                .read_file(agent_user_id, SETTINGS_PATH)
                .await
                .map_err(internal)?;
            let contents = renamed_settings(settings.as_deref(), name).map_err(internal)?;
            self.adapters
                .store
                .commit_file(
                    agent_user_id,
                    SETTINGS_PATH,
                    &contents,
                    RENAME_COMMIT_MESSAGE,
                )
                .await
                .map_err(internal)?;
        }

        if let Some(job_description) = &change.job_description {
            let persona = self
                .adapters
                .store
                .read_file(agent_user_id, PERSONA_PATH)
                .await
                .map_err(internal)?;
            let contents =
                persona_with_job(persona.as_deref(), job_description).map_err(internal)?;
            self.adapters
                .store
                .commit_file(agent_user_id, PERSONA_PATH, &contents, JOB_COMMIT_MESSAGE)
                .await
                .map_err(internal)?;
        }

        Ok(())
    }

    #[tracing::instrument(name = "agent_git.clone_token.mint", skip_all, fields(repo_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), minted_by = %agent_credentials::telemetry_id(minted_by.as_ref())), err)]
    async fn mint_clone_token(
        &self,
        minted_by: &MacroUserIdStr<'_>,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<MintedCloneToken, AgentGitError> {
        let repo = self
            .adapters
            .repos
            .find_repo(agent_user_id)
            .await
            .map_err(internal)?
            .ok_or(AgentGitError::NotFound)?;
        let is_admin = self
            .adapters
            .admins
            .is_team_admin(repo.team_id, minted_by)
            .await
            .map_err(internal)?;
        // Like a read with the admin's own credential: to anyone else, and
        // with the rollout off, the repo is missing.
        if !is_admin || !self.rollout_on(agent_user_id).await {
            return Err(AgentGitError::NotFound);
        }

        let token = CloneToken::generate();
        let expires_at =
            chrono::Utc::now() + chrono::Duration::from_std(CLONE_TOKEN_TTL).map_err(internal)?;
        self.adapters
            .repos
            .insert_clone_token(agent_user_id, &token.hash(), minted_by, expires_at)
            .await
            .map_err(internal)?;
        Ok(MintedCloneToken { token, expires_at })
    }

    async fn serve_git(
        &self,
        credential: GitCredential,
        agent_user_id: &MacroUserIdStr<'_>,
        mut request: GitRequest,
    ) -> Result<GitResponse, AgentGitError> {
        // A clone token is looked up before the repo, so a missing repo and
        // an existing one cost an unauthenticated caller the same queries.
        let stored_clone_token = match &credential {
            GitCredential::CloneToken(token) => Some(
                self.adapters
                    .repos
                    .find_clone_token(&token.hash())
                    .await
                    .map_err(internal)?,
            ),
            _ => None,
        };
        let repo = self
            .adapters
            .repos
            .find_repo(agent_user_id)
            .await
            .map_err(internal)?
            .ok_or(AgentGitError::InvalidToken)?;

        let access = request.endpoint.access();

        let is_repo_token = matches!(credential, GitCredential::RepoToken(_));
        let mut clone_token = None;
        match credential {
            GitCredential::RepoToken(token) => {
                if !repo.token_hash.matches(&token.hash()) {
                    return Err(AgentGitError::InvalidToken);
                }
            }
            GitCredential::CloneToken(token) => {
                let Some(stored) = stored_clone_token.flatten() else {
                    return Err(AgentGitError::InvalidToken);
                };
                if stored.agent_user_id.as_ref() != agent_user_id.as_ref() {
                    return Err(AgentGitError::InvalidToken);
                }
                if !stored.usable_for(agent_user_id, chrono::Utc::now()) {
                    return Err(AgentGitError::CloneTokenUsed);
                }
                // Only while its minter is still an admin of the repo's team.
                let still_admin = self
                    .adapters
                    .admins
                    .is_team_admin(repo.team_id, &stored.minted_by)
                    .await
                    .map_err(internal)?;
                if !still_admin {
                    return Err(AgentGitError::InvalidToken);
                }
                clone_token = Some(token.hash());
            }
            GitCredential::User(user_id) => {
                let is_admin = self
                    .adapters
                    .admins
                    .is_team_admin(repo.team_id, &user_id)
                    .await
                    .map_err(internal)?;

                // To anyone but an admin, the repo answers as a missing one.
                if !is_admin {
                    return Err(AgentGitError::InvalidToken);
                }
            }
        }

        // The kill switch: with the rollout off for the agent's creator (as
        // its brain checks it), its repo looks absent to every credential.
        // Checked after the credential, so an unauthenticated caller never
        // triggers a flag evaluation whose latency would tell it apart.
        if !self.rollout_on(agent_user_id).await {
            return Err(AgentGitError::InvalidToken);
        }

        // Admins read; only the agent's token pushes.
        if access == GitAccess::Push && !is_repo_token {
            return Err(AgentGitError::Forbidden(access));
        }

        if request.endpoint == GitEndpoint::Rpc(GitService::ReceivePack)
            && request.content_encoding.is_some()
        {
            return Err(AgentGitError::EncodedPush);
        }

        // Taken before the push budget, so a refused request spends none of it.
        let slot = self
            .slots
            .try_acquire(agent_user_id.as_ref())
            .ok_or(AgentGitError::ServerBusy)?;

        // A clone token is spent by the clone's upload-pack, taken as the
        // request starts (after its process slot, so a busy answer spends
        // nothing): of two racing, one wins, and a clone that fails after it
        // needs a new token. Its requests speak protocol v0, where a
        // fresh clone is the ref advertisement and then one upload-pack
        // (protocol v2 lists refs with an upload-pack of its own).
        if let Some(hash) = &clone_token {
            request.git_protocol = None;
            if request.endpoint == GitEndpoint::Rpc(GitService::UploadPack) {
                let spent = self
                    .adapters
                    .repos
                    .spend_clone_token(agent_user_id, hash)
                    .await
                    .map_err(internal)?;
                if !spent {
                    return Err(AgentGitError::CloneTokenUsed);
                }
            }
        }

        if request.endpoint == GitEndpoint::Rpc(GitService::UploadPack) {
            request.body = limit_body(
                request.body,
                self.limits.git.max_fetch_request_bytes,
                "fetch request exceeds its size limit",
            );
        }

        let receive_pack = request.endpoint == GitEndpoint::Rpc(GitService::ReceivePack);
        let mut max_input_size = None;
        let mut lock = None;
        if access == GitAccess::Push {
            let size_bytes = self
                .adapters
                .store
                .repo_size_bytes(agent_user_id)
                .await
                .map_err(internal)?;
            let limit_bytes = self.limits.max_repo_size_bytes;

            if size_bytes >= limit_bytes {
                return Err(AgentGitError::RepoTooLarge {
                    size_bytes,
                    limit_bytes,
                });
            }

            if receive_pack {
                // Rate-limit first, so a flood of pushes never reaches the lock.
                if !self
                    .adapters
                    .limiter
                    .try_acquire_push(agent_user_id)
                    .await
                    .map_err(internal)?
                {
                    return Err(AgentGitError::PushRateLimited);
                }

                // A push holds the repo's lock until its response ends, so
                // pushes from any replica, and management, never interleave
                // on disk. One that finds it held is busy: git retries.
                lock = Some(
                    self.adapters
                        .repos
                        .try_lock_repo(agent_user_id)
                        .await
                        .map_err(internal)?
                        .ok_or(AgentGitError::RepoBusy)?,
                );

                self.adapters
                    .repos
                    .record_push(agent_user_id, size_bytes)
                    .await
                    .map_err(internal)?;

                max_input_size = Some(limit_bytes - size_bytes);
                request.body = limit_body(
                    request.body,
                    limit_bytes - size_bytes,
                    "push exceeds the repo size limit",
                );
            }
        }

        // A push's hold also says when git is done with the repository, so
        // the caller can index what it pushed.
        let (finished, pushed) = if receive_pack {
            let (sender, waiter) = PushFinished::new();
            (Some(sender), Some(waiter))
        } else {
            (None, None)
        };
        let mut response = self
            .adapters
            .backend
            .serve(
                &AuthorizedRepo::new(repo.agent_user_id, access, max_input_size),
                request,
                // Fields drop in order: the repo's lock is released before
                // `finished` says git is done, so the index pass that waits
                // on it can take the lock.
                GitHold::new((slot, lock, finished)),
            )
            .await
            .map_err(internal)?;
        response.pushed = pushed;
        Ok(response)
    }

    #[tracing::instrument(name = "agent_git.index_jobs", skip_all, fields(repo_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), changed, invalid, removed), err)]
    async fn index_jobs(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<IndexOutcome, AgentGitError> {
        // Under the repo's lock, across replicas: passes never interleave,
        // and none runs during a push, so each reads `main` as it is now and
        // an older pass can't write over a newer one or delete what it added.
        let _lock = self
            .adapters
            .repos
            .lock_repo(agent_user_id)
            .await
            .map_err(internal)?;
        let Some(listing) = self
            .adapters
            .store
            .job_files(agent_user_id)
            .await
            .map_err(internal)?
        else {
            return Ok(IndexOutcome::default());
        };
        let indexed: HashMap<String, String> = self
            .adapters
            .repos
            .indexed_jobs(agent_user_id)
            .await
            .map_err(internal)?
            .into_iter()
            .collect();

        let mut outcome = IndexOutcome::default();
        let mut rows = Vec::new();
        for file in &listing.files {
            if indexed.get(&file.job_id) == Some(&file.blob_sha) {
                continue;
            }
            let contents = self
                .adapters
                .store
                .read_blob(agent_user_id, &file.blob_sha)
                .await
                .map_err(internal)?;
            match index_row(file, &listing.commit_sha, &contents) {
                Ok(row) => rows.push(row),
                // The agent's file, not ours to fix: left out until a push mends it.
                Err(_) => outcome.invalid += 1,
            }
        }
        let present: HashSet<&str> = listing
            .files
            .iter()
            .map(|file| file.job_id.as_str())
            .collect();
        let removed: Vec<String> = indexed
            .into_keys()
            .filter(|job_id| !present.contains(job_id.as_str()))
            .collect();
        outcome.changed = rows.len();
        outcome.removed = removed.len();
        if !rows.is_empty() || !removed.is_empty() {
            self.adapters
                .repos
                .replace_indexed_jobs(agent_user_id, &rows, &removed)
                .await
                .map_err(internal)?;
        }
        {
            let span = tracing::Span::current();
            span.record("changed", outcome.changed);
            span.record("invalid", outcome.invalid);
            span.record("removed", outcome.removed);
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod test;
