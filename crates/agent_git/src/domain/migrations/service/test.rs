use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use crate::domain::migrations::{
    ManifestFile, ManifestListing, MigrationIndexOutcome, MigrationNumber, MigrationStatus,
};

const AGENT: &str = "macro|agent@example.com";

fn record(number: u32, status: &str) -> String {
    format!(
        "---
number: {number}
title: Rename a key
why: The runtime reads the new name.
owner_message: May I rename it?
touches: [config/screen.json]
status: {status}
decided_at: 2026-12-02T10:00:00Z
decided_by: agent
---

The explanation.
"
    )
}

#[derive(Debug, thiserror::Error)]
#[error("fake failure")]
struct FakeError;

/// One repo's `main`, as path → contents; a blob's id is its path and contents.
#[derive(Clone, Default)]
struct FakeStore {
    files: Arc<Mutex<BTreeMap<String, String>>>,
}

impl FakeStore {
    fn write(&self, path: &str, contents: impl Into<String>) {
        self.files
            .lock()
            .unwrap()
            .insert(path.to_owned(), contents.into());
    }
}

fn blob_id(path: &str, contents: &str) -> String {
    format!("{path}:{contents}")
}

impl MigrationStore for FakeStore {
    type Err = FakeError;

    async fn migration_manifests(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<ManifestListing>, FakeError> {
        let files = self.files.lock().unwrap();
        Ok(Some(ManifestListing {
            commit_sha: "main".to_owned(),
            files: files
                .iter()
                .filter_map(|(path, contents)| {
                    let folder = path
                        .strip_prefix(".migrations/")?
                        .strip_suffix("/MIGRATION.md")?;
                    Some(ManifestFile {
                        number: MigrationNumber::from_folder(folder).ok()?,
                        blob_sha: blob_id(path, contents),
                    })
                })
                .collect(),
        }))
    }

    async fn read_blob(
        &self,
        _: &MacroUserIdStr<'_>,
        blob_sha: &str,
    ) -> Result<Vec<u8>, FakeError> {
        let files = self.files.lock().unwrap();
        files
            .iter()
            .find(|(path, contents)| blob_id(path, contents) == blob_sha)
            .map(|(_, contents)| contents.clone().into_bytes())
            .ok_or(FakeError)
    }
}

#[derive(Clone, Default)]
struct FakeRecords {
    exists: bool,
    rows: Arc<Mutex<HashMap<MigrationNumber, IndexedMigration>>>,
    /// Blobs read and written, per pass, to see that unchanged records are skipped.
    writes: Arc<Mutex<Vec<usize>>>,
}

impl MigrationRecords for FakeRecords {
    type Err = FakeError;
    type Lock = ();

    async fn lock_repo(&self, _: &MacroUserIdStr<'_>) -> Result<(), FakeError> {
        Ok(())
    }

    async fn repo_exists(&self, _: &MacroUserIdStr<'_>) -> Result<bool, FakeError> {
        Ok(self.exists)
    }

    async fn migrations(&self, _: &MacroUserIdStr<'_>) -> Result<Vec<IndexedMigration>, FakeError> {
        Ok(self.rows.lock().unwrap().values().cloned().collect())
    }

    async fn replace_migrations(
        &self,
        _: &MacroUserIdStr<'_>,
        rows: &[IndexedMigration],
        removed: &[MigrationNumber],
    ) -> Result<(), FakeError> {
        self.writes.lock().unwrap().push(rows.len());
        let mut stored = self.rows.lock().unwrap();
        for number in removed {
            stored.remove(number);
        }
        for row in rows {
            stored.insert(row.number, row.clone());
        }
        Ok(())
    }

    async fn unanswered(
        &self,
        _: MigrationNumber,
        _: u32,
    ) -> Result<Vec<MacroUserIdStr<'static>>, FakeError> {
        Ok(Vec::new())
    }
}

fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(AGENT.to_owned()).unwrap()
}

#[tokio::test]
async fn the_index_follows_the_records_and_skips_broken_ones() {
    let records = FakeRecords {
        exists: true,
        ..FakeRecords::default()
    };
    let store = FakeStore::default();
    let migrations = BrainMigrationService::new(records.clone(), store.clone());

    store.write(".migrations/02/MIGRATION.md", record(2, "declined"));
    store.write(".migrations/05/MIGRATION.md", "not a record");
    store.write(
        ".migrations/02/main.ts",
        "export const apply = async () => false;\n",
    );
    assert_eq!(
        migrations.index(&agent()).await.unwrap(),
        MigrationIndexOutcome {
            changed: 1,
            invalid: 1,
            removed: 0
        }
    );
    let rows = migrations.status(&agent()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, MigrationStatus::Declined);

    // Unchanged records aren't read or written again.
    assert_eq!(
        migrations.index(&agent()).await.unwrap(),
        MigrationIndexOutcome {
            changed: 0,
            invalid: 1,
            removed: 0
        }
    );
    assert_eq!(records.writes.lock().unwrap().as_slice(), [1]);

    // The teammate changes its mind and applies it.
    store.write(".migrations/02/MIGRATION.md", record(2, "applied"));
    migrations.index(&agent()).await.unwrap();
    assert_eq!(
        migrations.status(&agent()).await.unwrap()[0].status,
        MigrationStatus::Applied
    );

    // The record goes (a revert, say): so does its row.
    store
        .files
        .lock()
        .unwrap()
        .retain(|path, _| !path.starts_with(".migrations/02/"));
    assert_eq!(migrations.index(&agent()).await.unwrap().removed, 1);
    assert!(migrations.status(&agent()).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_agent_without_a_repo_has_no_status() {
    let migrations = BrainMigrationService::new(FakeRecords::default(), FakeStore::default());
    assert!(matches!(
        migrations.status(&agent()).await,
        Err(BrainMigrationError::NotFound)
    ));
}
