//! Asking teammates to run brain migrations, and indexing their answers.

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

use crate::domain::migrations::{
    IndexedMigration, MigrationCatalog, MigrationIndexOutcome, MigrationNumber, MigrationStatus,
    index_row, parse_manifest, reminded_manifest, requested_manifest,
};
use crate::domain::ports::{BrainMigrations, MigrationRecords, MigrationStore, TeammateWake};

/// What a migration's catalog entry shows an operator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    /// Its number.
    pub number: MigrationNumber,
    /// One line naming the change.
    pub title: String,
    /// Why.
    pub why: String,
    /// The runtime that expects it.
    pub requires: Option<String>,
    /// The paths it may change.
    pub touches: Vec<String>,
    /// Whether the teammate asks its owner first.
    pub ask_owner: bool,
    /// Whether reverting its commit undoes it.
    pub reversible: bool,
}

/// What asking for the computer's wake found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeOutcome {
    /// It was asleep and is waking (or will, once its host has room).
    Woken,
    /// It was already running.
    Awake,
    /// No computer runs this agent: it hears at its next start.
    NotAComputer,
    /// This service can't wake computers: it hears at its next wake.
    Unavailable,
    /// The wake failed (logged): it hears at its next wake.
    Failed,
}

/// What asking (or asking again) did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum AskOutcome {
    /// The request is on the teammate's `main`.
    Asked {
        /// The commit that asked.
        commit_sha: Option<String>,
        /// Whether its computer was woken to hear it.
        wake: WakeOutcome,
    },
    /// The migration is already in the repo; nothing was committed.
    AlreadyAsked {
        /// Where the teammate stands, when its manifest says.
        status: Option<MigrationStatus>,
    },
}

/// Errors from the brain migration use cases.
#[derive(Debug, thiserror::Error)]
pub enum BrainMigrationError {
    /// No repo for this agent.
    #[error("no workspace repo for this agent")]
    NotFound,
    /// This build carries no such migration.
    #[error("no brain migration {0} in this build")]
    UnknownMigration(MigrationNumber),
    /// Reminding a migration the teammate was never asked for.
    #[error("migration {0} was never asked of this teammate")]
    NotAsked(MigrationNumber),
    /// Reminding a migration the teammate already answered.
    #[error("migration {number} is {status}, not waiting for an answer")]
    NotWaiting {
        /// The migration.
        number: MigrationNumber,
        /// Its answer.
        status: MigrationStatus,
    },
    /// Anything else.
    #[error("internal error: {0}")]
    Internal(rootcause::Report),
}

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> BrainMigrationError {
    BrainMigrationError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// The adapters [`BrainMigrationService`] runs on.
pub struct BrainMigrationAdapters<Records, Store, Wake> {
    /// Rows and the repo lock.
    pub records: Records,
    /// The bare repos.
    pub store: Store,
    /// The teammates' computers.
    pub wake: Wake,
}

/// Implements [`BrainMigrations`].
pub struct BrainMigrationService<Records, Store, Wake> {
    adapters: BrainMigrationAdapters<Records, Store, Wake>,
    catalog: MigrationCatalog,
}

impl<Records, Store, Wake> BrainMigrationService<Records, Store, Wake> {
    /// Build the service over the migrations this build carries.
    pub fn new(
        adapters: BrainMigrationAdapters<Records, Store, Wake>,
        catalog: MigrationCatalog,
    ) -> Self {
        Self { adapters, catalog }
    }
}

/// The commit message that asks: `Ask for migration 02: <title>`. Its
/// trailer is not the teammate's `Macro-Migration`, which marks the commit
/// that applied it.
fn ask_message(verb: &str, number: MigrationNumber, title: &str) -> String {
    format!(
        "{verb} migration {number}: {title}\n\nMacro-Migration-Request: {}",
        number.get()
    )
}

impl<Records: MigrationRecords, Store: MigrationStore, Wake: TeammateWake>
    BrainMigrationService<Records, Store, Wake>
{
    /// Index the manifests on `main`; the caller holds the repo's lock, so
    /// passes never interleave and none runs during a push.
    async fn index_locked(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<MigrationIndexOutcome, BrainMigrationError> {
        let Some(listing) = self
            .adapters
            .store
            .migration_manifests(agent_user_id)
            .await
            .map_err(internal)?
        else {
            return Ok(MigrationIndexOutcome::default());
        };
        let indexed: HashMap<MigrationNumber, String> = self
            .adapters
            .records
            .migrations(agent_user_id)
            .await
            .map_err(internal)?
            .into_iter()
            .map(|row| (row.number, row.manifest_blob))
            .collect();

        let mut outcome = MigrationIndexOutcome::default();
        let mut rows = Vec::new();
        for file in &listing.files {
            if indexed.get(&file.number) == Some(&file.blob_sha) {
                continue;
            }
            let contents = self
                .adapters
                .store
                .read_blob(agent_user_id, &file.blob_sha)
                .await
                .map_err(internal)?;
            match index_row(file, &contents) {
                Ok(row) => rows.push(row),
                // The agent's file, not ours to fix: left out until a push mends it.
                Err(_) => outcome.invalid += 1,
            }
        }
        let present: HashSet<MigrationNumber> =
            listing.files.iter().map(|file| file.number).collect();
        let removed: Vec<MigrationNumber> = indexed
            .into_keys()
            .filter(|number| !present.contains(number))
            .collect();
        outcome.changed = rows.len();
        outcome.removed = removed.len();
        if !rows.is_empty() || !removed.is_empty() {
            self.adapters
                .records
                .replace_migrations(agent_user_id, &rows, &removed)
                .await
                .map_err(internal)?;
        }
        Ok(outcome)
    }

    async fn wake(&self, agent_user_id: &MacroUserIdStr<'_>) -> WakeOutcome {
        match self.adapters.wake.wake(agent_user_id).await {
            Ok(outcome) => outcome,
            Err(error) => {
                #[cfg(any(feature = "inbound", feature = "outbound"))]
                tracing::warn!(error = ?error, "could not wake the teammate for a brain migration");
                #[cfg(not(any(feature = "inbound", feature = "outbound")))]
                let _ = error;
                WakeOutcome::Failed
            }
        }
    }

    async fn existing_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Records::Lock, BrainMigrationError> {
        let lock = self
            .adapters
            .records
            .lock_repo(agent_user_id)
            .await
            .map_err(internal)?;
        if !self
            .adapters
            .records
            .repo_exists(agent_user_id)
            .await
            .map_err(internal)?
        {
            return Err(BrainMigrationError::NotFound);
        }
        Ok(lock)
    }
}

impl<Records: MigrationRecords, Store: MigrationStore, Wake: TeammateWake> BrainMigrations
    for BrainMigrationService<Records, Store, Wake>
{
    fn catalog(&self) -> Vec<CatalogEntry> {
        self.catalog
            .iter()
            .map(|migration| CatalogEntry {
                number: migration.number,
                title: migration.manifest.title.clone(),
                why: migration.manifest.why.clone(),
                requires: migration.manifest.requires.clone(),
                touches: migration.manifest.touches.clone(),
                ask_owner: migration.manifest.ask_owner,
                reversible: migration.manifest.reversible,
            })
            .collect()
    }

    async fn status(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<IndexedMigration>, BrainMigrationError> {
        if !self
            .adapters
            .records
            .repo_exists(agent_user_id)
            .await
            .map_err(internal)?
        {
            return Err(BrainMigrationError::NotFound);
        }
        let mut rows = self
            .adapters
            .records
            .migrations(agent_user_id)
            .await
            .map_err(internal)?;
        rows.sort_by_key(|row| row.number);
        Ok(rows)
    }

    #[cfg_attr(any(feature = "inbound", feature = "outbound"), tracing::instrument(name = "agent_git.migration.request", skip_all, fields(repo_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), migration = number.get(), outcome = tracing::field::Empty), err))]
    async fn request(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        number: MigrationNumber,
    ) -> Result<AskOutcome, BrainMigrationError> {
        let migration = self
            .catalog
            .get(number)
            .ok_or(BrainMigrationError::UnknownMigration(number))?;
        let lock = self.existing_repo(agent_user_id).await?;
        // Under the lock, so no push lands between this read and the commit.
        if let Some(current) = self
            .adapters
            .store
            .read_file(agent_user_id, &number.manifest_path())
            .await
            .map_err(internal)?
        {
            let status = std::str::from_utf8(&current)
                .ok()
                .and_then(|text| parse_manifest(text).ok())
                .and_then(|manifest| manifest.status);
            #[cfg(any(feature = "inbound", feature = "outbound"))]
            tracing::Span::current().record("outcome", "already_asked");
            return Ok(AskOutcome::AlreadyAsked { status });
        }
        let manifest = requested_manifest(migration.manifest_text, Utc::now()).map_err(internal)?;
        let commit_sha = self
            .adapters
            .store
            .commit_files(
                agent_user_id,
                &[
                    (number.manifest_path(), manifest.into_bytes()),
                    (number.program_path(), migration.program.as_bytes().to_vec()),
                ],
                &ask_message("Ask for", number, &migration.manifest.title),
            )
            .await
            .map_err(internal)?;
        self.index_locked(agent_user_id).await?;
        drop(lock);
        let wake = self.wake(agent_user_id).await;
        #[cfg(any(feature = "inbound", feature = "outbound"))]
        tracing::Span::current().record("outcome", "asked");
        Ok(AskOutcome::Asked { commit_sha, wake })
    }

    #[cfg_attr(any(feature = "inbound", feature = "outbound"), tracing::instrument(name = "agent_git.migration.remind", skip_all, fields(repo_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), migration = number.get()), err))]
    async fn remind(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        number: MigrationNumber,
    ) -> Result<AskOutcome, BrainMigrationError> {
        let lock = self.existing_repo(agent_user_id).await?;
        let current = self
            .adapters
            .store
            .read_file(agent_user_id, &number.manifest_path())
            .await
            .map_err(internal)?
            .ok_or(BrainMigrationError::NotAsked(number))?;
        let current = String::from_utf8(current).map_err(internal)?;
        let manifest = parse_manifest(&current).map_err(internal)?;
        match manifest.status {
            Some(MigrationStatus::Requested) => {}
            Some(status) => return Err(BrainMigrationError::NotWaiting { number, status }),
            None => return Err(BrainMigrationError::NotAsked(number)),
        }
        let reminded = reminded_manifest(&current, Utc::now()).map_err(internal)?;
        let commit_sha = self
            .adapters
            .store
            .commit_files(
                agent_user_id,
                &[(number.manifest_path(), reminded.into_bytes())],
                &ask_message("Ask again for", number, &manifest.title),
            )
            .await
            .map_err(internal)?;
        self.index_locked(agent_user_id).await?;
        drop(lock);
        let wake = self.wake(agent_user_id).await;
        Ok(AskOutcome::Asked { commit_sha, wake })
    }

    #[cfg_attr(any(feature = "inbound", feature = "outbound"), tracing::instrument(name = "agent_git.migration.index", skip_all, fields(repo_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), changed, invalid, removed), err))]
    async fn index(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<MigrationIndexOutcome, BrainMigrationError> {
        let _lock = self
            .adapters
            .records
            .lock_repo(agent_user_id)
            .await
            .map_err(internal)?;
        let outcome = self.index_locked(agent_user_id).await?;
        #[cfg(any(feature = "inbound", feature = "outbound"))]
        {
            let span = tracing::Span::current();
            span.record("changed", outcome.changed);
            span.record("invalid", outcome.invalid);
            span.record("removed", outcome.removed);
        }
        Ok(outcome)
    }

    async fn unasked(
        &self,
        number: MigrationNumber,
        limit: u32,
    ) -> Result<Vec<MacroUserIdStr<'static>>, BrainMigrationError> {
        if self.catalog.get(number).is_none() {
            return Err(BrainMigrationError::UnknownMigration(number));
        }
        self.adapters
            .records
            .unasked(number, limit)
            .await
            .map_err(internal)
    }

    async fn waiting(
        &self,
        number: MigrationNumber,
        older_than: chrono::Duration,
        limit: u32,
    ) -> Result<Vec<MacroUserIdStr<'static>>, BrainMigrationError> {
        self.adapters
            .records
            .waiting(number, Utc::now() - older_than, limit)
            .await
            .map_err(internal)
    }
}

#[cfg(test)]
mod test;
