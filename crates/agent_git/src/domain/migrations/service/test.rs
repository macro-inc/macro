use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use crate::domain::migrations::{
    EmbeddedMigration, ManifestFile, ManifestListing, MigrationCatalog, MigrationNumber,
};

const AGENT: &str = "macro|agent@example.com";

const SOURCE: &str = "---
number: 2
title: Rename a key
why: The runtime reads the new name.
touches: [config/screen.json]
ask_owner: true
reversible: true
---

The explanation.
";

const PROGRAM: &str = "export const apply = async () => false;\n";

#[derive(Debug, thiserror::Error)]
#[error("fake failure")]
struct FakeError;

/// One repo's `main`, as path → contents; a blob's id is its path and contents.
#[derive(Clone, Default)]
struct FakeStore {
    files: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    commits: Arc<Mutex<Vec<String>>>,
}

impl FakeStore {
    fn manifest(&self, folder: &str) -> String {
        String::from_utf8(
            self.files
                .lock()
                .unwrap()
                .get(&format!(".migrations/{folder}/MIGRATION.md"))
                .cloned()
                .unwrap(),
        )
        .unwrap()
    }

    fn write(&self, path: &str, contents: impl Into<Vec<u8>>) {
        self.files
            .lock()
            .unwrap()
            .insert(path.to_owned(), contents.into());
    }
}

fn blob_id(path: &str, contents: &[u8]) -> String {
    format!("{path}:{}", String::from_utf8_lossy(contents))
}

impl MigrationStore for FakeStore {
    type Err = FakeError;

    async fn migration_manifests(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<ManifestListing>, FakeError> {
        let files = self.files.lock().unwrap();
        Ok(Some(ManifestListing {
            commit_sha: format!("commit-{}", self.commits.lock().unwrap().len()),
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

    async fn read_file(
        &self,
        _: &MacroUserIdStr<'_>,
        path: &str,
    ) -> Result<Option<Vec<u8>>, FakeError> {
        Ok(self.files.lock().unwrap().get(path).cloned())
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
            .map(|(_, contents)| contents.clone())
            .ok_or(FakeError)
    }

    async fn commit_files(
        &self,
        _: &MacroUserIdStr<'_>,
        files: &[(String, Vec<u8>)],
        message: &str,
    ) -> Result<Option<String>, FakeError> {
        let mut stored = self.files.lock().unwrap();
        if files
            .iter()
            .all(|(path, contents)| stored.get(path) == Some(contents))
        {
            return Ok(None);
        }
        for (path, contents) in files {
            stored.insert(path.clone(), contents.clone());
        }
        let mut commits = self.commits.lock().unwrap();
        commits.push(message.to_owned());
        Ok(Some(format!("commit-{}", commits.len())))
    }
}

#[derive(Clone, Default)]
struct FakeRecords {
    exists: bool,
    rows: Arc<Mutex<HashMap<MigrationNumber, IndexedMigration>>>,
    /// Locks taken.
    locks: Arc<Mutex<usize>>,
}

impl FakeRecords {
    fn with_repo() -> Self {
        Self {
            exists: true,
            ..Self::default()
        }
    }
}

impl MigrationRecords for FakeRecords {
    type Err = FakeError;
    type Lock = ();

    async fn lock_repo(&self, _: &MacroUserIdStr<'_>) -> Result<(), FakeError> {
        *self.locks.lock().unwrap() += 1;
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
        let mut stored = self.rows.lock().unwrap();
        for number in removed {
            stored.remove(number);
        }
        for row in rows {
            stored.insert(row.number, row.clone());
        }
        Ok(())
    }

    async fn unasked(
        &self,
        _: MigrationNumber,
        _: u32,
    ) -> Result<Vec<MacroUserIdStr<'static>>, FakeError> {
        Ok(Vec::new())
    }

    async fn waiting(
        &self,
        _: MigrationNumber,
        _: DateTime<Utc>,
        _: u32,
    ) -> Result<Vec<MacroUserIdStr<'static>>, FakeError> {
        Ok(Vec::new())
    }
}

/// A wake that answers `Ok(outcome)`, or fails when `None`.
struct FakeWake(Option<WakeOutcome>);

impl TeammateWake for FakeWake {
    type Err = FakeError;

    async fn wake(&self, _: &MacroUserIdStr<'_>) -> Result<WakeOutcome, FakeError> {
        self.0.ok_or(FakeError)
    }
}

fn service(
    records: FakeRecords,
    store: FakeStore,
    wake: Option<WakeOutcome>,
) -> BrainMigrationService<FakeRecords, FakeStore, FakeWake> {
    BrainMigrationService::new(
        BrainMigrationAdapters {
            records,
            store,
            wake: FakeWake(wake),
        },
        MigrationCatalog::new(&[EmbeddedMigration {
            folder: "02",
            manifest: SOURCE,
            program: PROGRAM,
        }])
        .unwrap(),
    )
}

fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(AGENT.to_owned()).unwrap()
}

fn two() -> MigrationNumber {
    MigrationNumber::new(2).unwrap()
}

#[tokio::test]
async fn asking_commits_the_manifest_and_program_indexes_and_wakes() {
    let records = FakeRecords::with_repo();
    let store = FakeStore::default();
    let migrations = service(records.clone(), store.clone(), Some(WakeOutcome::Woken));

    let asked = migrations.request(&agent(), two()).await.unwrap();
    assert_eq!(
        asked,
        AskOutcome::Asked {
            commit_sha: Some("commit-1".to_owned()),
            wake: WakeOutcome::Woken,
        }
    );
    assert_eq!(
        store
            .files
            .lock()
            .unwrap()
            .get(".migrations/02/main.ts")
            .map(Vec::as_slice),
        Some(PROGRAM.as_bytes())
    );
    let manifest = store.manifest("02");
    assert!(manifest.contains("status: requested"), "{manifest}");
    assert_eq!(
        store.commits.lock().unwrap().as_slice(),
        ["Ask for migration 02: Rename a key\n\nMacro-Migration-Request: 2"]
    );
    let rows = migrations.status(&agent()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, MigrationStatus::Requested);
    assert_eq!(*records.locks.lock().unwrap(), 1);
}

#[tokio::test]
async fn asking_again_leaves_the_repo_alone_and_says_where_it_stands() {
    let store = FakeStore::default();
    let migrations = service(
        FakeRecords::with_repo(),
        store.clone(),
        Some(WakeOutcome::Awake),
    );
    migrations.request(&agent(), two()).await.unwrap();
    let declined = store
        .manifest("02")
        .replace("status: requested", "status: declined");
    store.write(".migrations/02/MIGRATION.md", declined);

    assert_eq!(
        migrations.request(&agent(), two()).await.unwrap(),
        AskOutcome::AlreadyAsked {
            status: Some(MigrationStatus::Declined)
        }
    );
    assert_eq!(store.commits.lock().unwrap().len(), 1);
    assert!(matches!(
        migrations.remind(&agent(), two()).await,
        Err(BrainMigrationError::NotWaiting {
            status: MigrationStatus::Declined,
            ..
        })
    ));
}

#[tokio::test]
async fn a_failed_wake_still_asks() {
    let migrations = service(FakeRecords::with_repo(), FakeStore::default(), None);
    assert!(matches!(
        migrations.request(&agent(), two()).await.unwrap(),
        AskOutcome::Asked {
            wake: WakeOutcome::Failed,
            ..
        }
    ));
}

#[tokio::test]
async fn unknown_migrations_missing_repos_and_unasked_reminders_are_refused() {
    let missing = service(FakeRecords::default(), FakeStore::default(), None);
    assert!(matches!(
        missing.request(&agent(), two()).await,
        Err(BrainMigrationError::NotFound)
    ));
    let present = service(FakeRecords::with_repo(), FakeStore::default(), None);
    assert!(matches!(
        present
            .request(&agent(), MigrationNumber::new(3).unwrap())
            .await,
        Err(BrainMigrationError::UnknownMigration(_))
    ));
    assert!(matches!(
        present.remind(&agent(), two()).await,
        Err(BrainMigrationError::NotAsked(_))
    ));
}

#[tokio::test]
async fn the_index_follows_the_manifests_and_skips_broken_ones() {
    let store = FakeStore::default();
    let migrations = service(
        FakeRecords::with_repo(),
        store.clone(),
        Some(WakeOutcome::Awake),
    );
    migrations.request(&agent(), two()).await.unwrap();

    // The teammate answers, and writes a broken manifest for another number.
    let applied = store
        .manifest("02")
        .replace("status: requested", "status: applied\ndecided_by: agent");
    store.write(".migrations/02/MIGRATION.md", applied);
    store.write(".migrations/05/MIGRATION.md", "not a manifest");
    assert_eq!(
        migrations.index(&agent()).await.unwrap(),
        MigrationIndexOutcome {
            changed: 1,
            invalid: 1,
            removed: 0
        }
    );
    let rows = migrations.status(&agent()).await.unwrap();
    assert_eq!(rows[0].status, MigrationStatus::Applied);
    assert_eq!(rows[0].decided_by.as_deref(), Some("agent"));

    // The folder goes: so does its row.
    store
        .files
        .lock()
        .unwrap()
        .retain(|path, _| !path.starts_with(".migrations/02/"));
    assert_eq!(migrations.index(&agent()).await.unwrap().removed, 1);
    assert!(migrations.status(&agent()).await.unwrap().is_empty());
}
