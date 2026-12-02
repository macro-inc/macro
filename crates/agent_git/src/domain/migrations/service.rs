//! Indexing teammates' answers to brain migrations, and reading them back.

use std::collections::{HashMap, HashSet};

use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::migrations::{
    IndexedMigration, MigrationIndexOutcome, MigrationNumber, index_row,
};
use crate::domain::ports::{BrainMigrations, MigrationRecords, MigrationStore};

/// Errors from the brain migration use cases.
#[derive(Debug, thiserror::Error)]
pub enum BrainMigrationError {
    /// No repo for this agent.
    #[error("no workspace repo for this agent")]
    NotFound,
    /// Anything else.
    #[error("internal error: {0}")]
    Internal(rootcause::Report),
}

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> BrainMigrationError {
    BrainMigrationError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// Implements [`BrainMigrations`].
pub struct BrainMigrationService<Records, Store> {
    records: Records,
    store: Store,
}

impl<Records, Store> BrainMigrationService<Records, Store> {
    /// Build the service: rows and the repo lock, and the bare repos.
    pub fn new(records: Records, store: Store) -> Self {
        Self { records, store }
    }
}

impl<Records: MigrationRecords, Store: MigrationStore> BrainMigrations
    for BrainMigrationService<Records, Store>
{
    async fn status(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<IndexedMigration>, BrainMigrationError> {
        if !self
            .records
            .repo_exists(agent_user_id)
            .await
            .map_err(internal)?
        {
            return Err(BrainMigrationError::NotFound);
        }
        let mut rows = self
            .records
            .migrations(agent_user_id)
            .await
            .map_err(internal)?;
        rows.sort_by_key(|row| row.number);
        Ok(rows)
    }

    #[cfg_attr(any(feature = "inbound", feature = "outbound"), tracing::instrument(name = "agent_git.migration.index", skip_all, fields(repo_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), changed, invalid, removed), err))]
    async fn index(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<MigrationIndexOutcome, BrainMigrationError> {
        // Under the repo's lock, across replicas: passes never interleave,
        // and none runs during a push, so each reads `main` as it is now and
        // an older pass can't write over a newer one.
        let _lock = self
            .records
            .lock_repo(agent_user_id)
            .await
            .map_err(internal)?;
        let Some(listing) = self
            .store
            .migration_manifests(agent_user_id)
            .await
            .map_err(internal)?
        else {
            return Ok(MigrationIndexOutcome::default());
        };
        let indexed: HashMap<MigrationNumber, String> = self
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
                .store
                .read_blob(agent_user_id, &file.blob_sha)
                .await
                .map_err(internal)?;
            match index_row(file, &contents) {
                Ok(row) => rows.push(row),
                // The agent's file, not ours to fix: left out until a push mends it.
                Err(error) => {
                    outcome.invalid += 1;
                    #[cfg(any(feature = "inbound", feature = "outbound"))]
                    tracing::warn!(
                        migration = file.number.get(),
                        error = %error,
                        "a brain migration record doesn't parse; left out of the index"
                    );
                    #[cfg(not(any(feature = "inbound", feature = "outbound")))]
                    let _ = error;
                }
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
            self.records
                .replace_migrations(agent_user_id, &rows, &removed)
                .await
                .map_err(internal)?;
        }
        #[cfg(any(feature = "inbound", feature = "outbound"))]
        {
            let span = tracing::Span::current();
            span.record("changed", outcome.changed);
            span.record("invalid", outcome.invalid);
            span.record("removed", outcome.removed);
        }
        Ok(outcome)
    }

    async fn unanswered(
        &self,
        number: MigrationNumber,
        limit: u32,
    ) -> Result<Vec<MacroUserIdStr<'static>>, BrainMigrationError> {
        self.records
            .unanswered(number, limit)
            .await
            .map_err(internal)
    }
}

#[cfg(test)]
mod test;
