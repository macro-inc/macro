use crate::driver::{self, Db, WalCheckpoint, WalPosition};
use crate::key::RecordKey;
use crate::sql::{Ordinals, Sql, SqlPart, UnreportedSql};
use crate::{PhysicalResetReason, TursoStorageError};
use cache_core::channel_timeline::{ChannelEntries, ChannelGuard, ChannelGuardQuery, ChannelWrite};
use cache_core::codec::{
    CACHE_FORMAT_VERSION, MIGRATABLE_CACHE_FORMAT_VERSIONS, cache_namespace,
    decode_format_3_record, decode_record, decode_record_updates, encode_record,
    encode_record_updates, namespace_versions,
};
use cache_core::predicate::reconciliation::{
    PredicateBaselineEntry, PredicateReconciliation, predicate_membership,
    reconcile_predicate_baseline,
};
use cache_core::predicate::{
    OptimisticShadowReconciliation, OptimisticUpsertReconciliation, PredicateIndexStorage,
    PredicateQueryResult, ProjectionIncompleteKind, ProjectionMutation, ProjectionState,
    StagedOptimisticProjectionOwner, apply_authoritative_projection_mutations,
};
use cache_core::queue::{
    ClaimedMutation, MutationClaimRequest, MutationClaimToken, MutationId, MutationQueueSnapshot,
    MutationRequest, MutationUpsertKind, MutationUpsertResult, NewQueuedMutation,
    PersistedOptimisticLayer, QueuedMutation, StoredMutation,
};
use cache_core::search::{
    QUICK_ACCESS_PROJECTION_VERSION, QUICK_ACCESS_TYPENAMES, SearchCursor, SearchDocument,
    SearchDocumentRef, SearchProfile, SearchQuery, project_encoded_search_documents,
    project_search_documents,
};
use cache_core::store::{QueueDiagnostics, QueueDiagnosticsAvailability, Storage};
use cache_core::value::{EntityKey, Record};
use predicate_index::{
    EffectiveOptimisticProjection, OptimisticProjectionState, OptimisticUncertainty, PredicateExpr,
    Profile, RangeBound, RecordKey as PredicateRecordKey, SortDirection, Token,
    ValidatedIndexQuery,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use turso_core::{Numeric, Value};

#[cfg(test)]
use predicate_index::PendingOptimisticProjection;

#[cfg(not(target_arch = "wasm32"))]
use std::io::ErrorKind;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Mutex;
#[cfg(not(target_arch = "wasm32"))]
use turso_core::{Database, IO, MemoryIO, OpenOptions, PlatformIO, SqliteDialect, TempStore};
#[cfg(target_arch = "wasm32")]
use turso_opfs::{
    CloseFailure, ClosedSession, ConnectedOpfsSession, OpenDisposition, OpfsError, OpfsOwner,
    ResetFailure,
};

#[cfg(target_arch = "wasm32")]
pub use queue_salvage::read_queue;
pub use queue_salvage::{QueueImport, QueueLoss, QueueRead, SalvageFile, SalvagedQueue};

/// Frozen storage schema version, independent of cache postcard versions.
pub const STORAGE_SCHEMA_VERSION: u32 = 15;

const QUICK_ACCESS_PROJECTION_VERSION_KEY: &str = "quick_access_projection_version";
const SEARCH_REBUILD_BATCH_SIZE: i64 = 256;
const SEARCH_REBUILD_RECORDS: &str =
    "SELECT id, value FROM records WHERE __typename = ?1 ORDER BY id LIMIT ?2";
const SEARCH_REBUILD_RECORDS_AFTER: &str =
    "SELECT id, value FROM records WHERE __typename = ?1 AND id > ?2 ORDER BY id LIMIT ?3";

#[cfg(feature = "migration-test-hooks")]
pub use migration::test_hooks as migration_test_hooks;
pub use schema_store::{SchemaAdoption, Unrecorded};

/// Coarse outcome of validating a Turso database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TursoStorageOpenOutcome {
    /// Existing compatible storage was validated and preserved.
    OpenedExisting,
    /// A fresh physical database was initialized.
    OpenedNew,
}

const CREATE_SCHEMA: [&str; 29] = [
    "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
    "CREATE TABLE records (__typename TEXT NOT NULL, id TEXT NOT NULL, value BLOB NOT NULL, PRIMARY KEY (__typename, id))",
    "CREATE TABLE search_documents (profile TEXT NOT NULL, __typename TEXT NOT NULL, id TEXT NOT NULL, bucket TEXT NOT NULL, search_text TEXT NOT NULL, timestamp_ms INTEGER NOT NULL, source_hash TEXT NOT NULL, PRIMARY KEY (profile, __typename, id))",
    "CREATE INDEX search_documents_browse_idx ON search_documents(profile, bucket, timestamp_ms DESC, __typename, id, search_text, source_hash)",
    "CREATE TABLE mutation_queue (id INTEGER PRIMARY KEY AUTOINCREMENT, uuid TEXT NOT NULL, superseded INTEGER NOT NULL DEFAULT 0, query TEXT NOT NULL, operation_name TEXT, variables_json TEXT NOT NULL, identity TEXT, attempt_count INTEGER NOT NULL DEFAULT 0, next_attempt_at_ms INTEGER, lease_owner TEXT, lease_generation INTEGER NOT NULL DEFAULT 0, lease_expires_at_ms INTEGER, last_error TEXT, created_at_ms INTEGER NOT NULL)",
    "CREATE INDEX mutation_queue_created_at_ms_idx ON mutation_queue(created_at_ms)",
    "CREATE UNIQUE INDEX mutation_queue_current_uuid_idx ON mutation_queue(uuid) WHERE superseded = 0",
    "CREATE TABLE optimistic_layers (mutation_id INTEGER PRIMARY KEY, optimistic_data_json TEXT NOT NULL, normalized_updates BLOB NOT NULL, FOREIGN KEY (mutation_id) REFERENCES mutation_queue(id) ON DELETE CASCADE)",
    "CREATE TABLE index_documents (id INTEGER PRIMARY KEY, record_key TEXT NOT NULL, profile TEXT NOT NULL, partition TEXT NOT NULL, state INTEGER NOT NULL)",
    "CREATE UNIQUE INDEX index_documents_record_key_idx ON index_documents(record_key)",
    "CREATE INDEX index_documents_scope_idx ON index_documents(profile, partition, state, id)",
    "CREATE TABLE exact_facts (document_id INTEGER NOT NULL, attribute TEXT NOT NULL, value BLOB NOT NULL, PRIMARY KEY (document_id, attribute, value), FOREIGN KEY (document_id) REFERENCES index_documents(id) ON DELETE CASCADE)",
    "CREATE INDEX exact_facts_lookup_idx ON exact_facts(attribute, value, document_id)",
    "CREATE TABLE integer_facts (document_id INTEGER NOT NULL, attribute TEXT NOT NULL, value INTEGER NOT NULL, PRIMARY KEY (document_id, attribute, value), FOREIGN KEY (document_id) REFERENCES index_documents(id) ON DELETE CASCADE)",
    "CREATE INDEX integer_facts_lookup_idx ON integer_facts(attribute, value, document_id)",
    "CREATE TABLE sort_facts (document_id INTEGER NOT NULL, attribute TEXT NOT NULL, value INTEGER NOT NULL, PRIMARY KEY (document_id, attribute), FOREIGN KEY (document_id) REFERENCES index_documents(id) ON DELETE CASCADE)",
    "CREATE INDEX sort_facts_lookup_idx ON sort_facts(attribute, value, document_id)",
    "CREATE TABLE optimistic_index_documents (id INTEGER PRIMARY KEY, owner_mutation_id INTEGER NOT NULL, record_key TEXT NOT NULL, profile TEXT NOT NULL, partition TEXT NOT NULL, state INTEGER NOT NULL, incomplete_kind INTEGER, FOREIGN KEY (owner_mutation_id) REFERENCES optimistic_layers(mutation_id) ON DELETE CASCADE)",
    "CREATE UNIQUE INDEX optimistic_index_documents_record_key_idx ON optimistic_index_documents(record_key)",
    "CREATE INDEX optimistic_index_documents_owner_idx ON optimistic_index_documents(owner_mutation_id, id)",
    "CREATE INDEX optimistic_index_documents_scope_idx ON optimistic_index_documents(profile, partition, state, id)",
    "CREATE TABLE optimistic_exact_facts (document_id INTEGER NOT NULL, attribute TEXT NOT NULL, value BLOB NOT NULL, PRIMARY KEY (document_id, attribute, value), FOREIGN KEY (document_id) REFERENCES optimistic_index_documents(id) ON DELETE CASCADE)",
    "CREATE TABLE optimistic_integer_facts (document_id INTEGER NOT NULL, attribute TEXT NOT NULL, value INTEGER NOT NULL, PRIMARY KEY (document_id, attribute, value), FOREIGN KEY (document_id) REFERENCES optimistic_index_documents(id) ON DELETE CASCADE)",
    "CREATE TABLE optimistic_sort_facts (document_id INTEGER NOT NULL, attribute TEXT NOT NULL, value INTEGER NOT NULL, PRIMARY KEY (document_id, attribute), FOREIGN KEY (document_id) REFERENCES optimistic_index_documents(id) ON DELETE CASCADE)",
    "CREATE TABLE optimistic_uncertain_attributes (document_id INTEGER NOT NULL, attribute TEXT NOT NULL, PRIMARY KEY (document_id, attribute), FOREIGN KEY (document_id) REFERENCES optimistic_index_documents(id) ON DELETE CASCADE)",
    "CREATE INDEX optimistic_exact_facts_lookup_idx ON optimistic_exact_facts(attribute, value, document_id)",
    "CREATE INDEX optimistic_integer_facts_lookup_idx ON optimistic_integer_facts(attribute, value, document_id)",
    "CREATE INDEX optimistic_sort_facts_lookup_idx ON optimistic_sort_facts(attribute, value, document_id)",
    contact_search::CREATE_INDEX,
];
const RECORD_GET: &str = "SELECT value FROM records WHERE __typename = ?1 AND id = ?2";
const RECORD_UPSERT: &str = "INSERT INTO records (__typename, id, value) VALUES (?1, ?2, ?3) ON CONFLICT (__typename, id) DO UPDATE SET value = excluded.value";
const RECORD_UPSERT_PREFIX: &str = "INSERT INTO records (__typename, id, value) VALUES ";
const RECORD_UPSERT_SUFFIX: &str =
    " ON CONFLICT (__typename, id) DO UPDATE SET value = excluded.value";
const RECORD_DELETE: &str = "DELETE FROM records WHERE __typename = ?1 AND id = ?2";
// Turso otherwise chooses the browse index's profile prefix for a direct composite-key delete.
// Force a point lookup through the existing primary-key index, then delete by its rowid.
const SEARCH_ROWID: &str = "SELECT rowid FROM search_documents INDEXED BY sqlite_autoindex_search_documents_1 WHERE profile = ? AND __typename = ? AND id = ?";
const SEARCH_DELETE: &str = "DELETE FROM search_documents WHERE rowid = ?1";
const SEARCH_UPSERT: &str = "INSERT INTO search_documents (profile, __typename, id, bucket, search_text, timestamp_ms, source_hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT (profile, __typename, id) DO UPDATE SET bucket = excluded.bucket, search_text = excluded.search_text, timestamp_ms = excluded.timestamp_ms, source_hash = excluded.source_hash";
const SEARCH_UPSERT_PREFIX: &str = "INSERT INTO search_documents (profile, __typename, id, bucket, search_text, timestamp_ms, source_hash) VALUES ";
const SEARCH_UPSERT_ROW: &str = "(?, ?, ?, ?, ?, ?, ?)";
const SEARCH_UPSERT_SUFFIX: &str = " ON CONFLICT (profile, __typename, id) DO UPDATE SET bucket = excluded.bucket, search_text = excluded.search_text, timestamp_ms = excluded.timestamp_ms, source_hash = excluded.source_hash";
const SEARCH_WRITE_BATCH_SIZE: usize = 100;
const SEARCH_LOAD: &str = "SELECT __typename, id, bucket, search_text, timestamp_ms, source_hash FROM search_documents INDEXED BY search_documents_browse_idx WHERE profile = ?1 AND bucket = ?2";
const SEARCH_BROWSE: &str = "SELECT __typename, id, bucket, search_text, timestamp_ms, source_hash FROM search_documents INDEXED BY search_documents_browse_idx WHERE profile = ?1 AND bucket = ?2 ORDER BY timestamp_ms DESC, __typename ASC, id ASC LIMIT ?3";
const SEARCH_BROWSE_AFTER: &str = "SELECT __typename, id, bucket, search_text, timestamp_ms, source_hash FROM search_documents INDEXED BY search_documents_browse_idx WHERE profile = ?1 AND bucket = ?2 AND (timestamp_ms < ?3 OR (timestamp_ms = ?3 AND (__typename > ?4 OR (__typename = ?4 AND id > ?5)))) ORDER BY timestamp_ms DESC, __typename ASC, id ASC LIMIT ?6";
/// An incomplete document of one partition that no optimistic layer shadows:
/// any state but 0. Each side of the union seeks the scope index past the
/// complete documents (`state <> 0` walks every one of them). Writers store
/// 1 to 3, so the `state < 0` side only guards a malformed file.
const INCOMPLETE_SCOPE_DOCUMENT: &str = "SELECT 1 FROM (SELECT d.record_key FROM index_documents AS d WHERE d.profile = ?1 AND d.partition = ?2 AND d.state > 0 UNION ALL SELECT d.record_key FROM index_documents AS d WHERE d.profile = ?1 AND d.partition = ?2 AND d.state < 0) AS d WHERE NOT EXISTS (SELECT 1 FROM optimistic_index_documents AS o WHERE o.record_key = d.record_key) LIMIT 1";
const INDEX_DOCUMENT_UPSERT: &str = "INSERT INTO index_documents (record_key, profile, partition, state) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (record_key) DO UPDATE SET profile = excluded.profile, partition = excluded.partition, state = excluded.state RETURNING id";
const INDEX_DOCUMENT_ID: &str = "SELECT id FROM index_documents WHERE record_key = ?1";
const INDEX_DOCUMENT_DELETE: &str = "DELETE FROM index_documents WHERE record_key = ?1";
const INDEX_FACTS_DELETE: [&str; 3] = [
    "DELETE FROM exact_facts WHERE document_id = ?1",
    "DELETE FROM integer_facts WHERE document_id = ?1",
    "DELETE FROM sort_facts WHERE document_id = ?1",
];
const EXACT_FACT_DELETE: &str =
    "DELETE FROM exact_facts WHERE document_id = ?1 AND attribute = ?2 AND value = ?3";
const INTEGER_FACT_DELETE: &str =
    "DELETE FROM integer_facts WHERE document_id = ?1 AND attribute = ?2 AND value = ?3";
const SORT_FACT_DELETE: &str =
    "DELETE FROM sort_facts WHERE document_id = ?1 AND attribute = ?2 AND value = ?3";
const EXACT_FACT_INSERT: &str =
    "INSERT INTO exact_facts (document_id, attribute, value) VALUES (?1, ?2, ?3)";
const INTEGER_FACT_INSERT: &str =
    "INSERT INTO integer_facts (document_id, attribute, value) VALUES (?1, ?2, ?3)";
const SORT_FACT_INSERT: &str =
    "INSERT INTO sort_facts (document_id, attribute, value) VALUES (?1, ?2, ?3)";
const QUEUE_INSERT: &str = "INSERT INTO mutation_queue (uuid, superseded, query, operation_name, variables_json, identity, attempt_count, next_attempt_at_ms, lease_owner, lease_generation, lease_expires_at_ms, last_error, created_at_ms) VALUES (?1, 0, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)";
const LAYER_INSERT: &str = "INSERT INTO optimistic_layers (mutation_id, optimistic_data_json, normalized_updates) VALUES (?1, ?2, ?3)";
const QUEUE_SELECT: &str = "SELECT m.id, m.uuid, m.superseded, m.query, m.operation_name, m.variables_json, m.identity, m.attempt_count, m.next_attempt_at_ms, m.lease_owner, m.lease_generation, m.lease_expires_at_ms, m.last_error, m.created_at_ms, o.optimistic_data_json, o.normalized_updates, r.value FROM mutation_queue AS m LEFT JOIN optimistic_layers AS o ON o.mutation_id = m.id LEFT JOIN meta AS r ON r.key = 'mutation-server-failures:' || m.id ORDER BY m.id ASC";
const QUEUE_HEAD_SELECT: &str = "SELECT m.id, m.uuid, m.superseded, m.query, m.operation_name, m.variables_json, m.identity, m.attempt_count, m.next_attempt_at_ms, m.lease_owner, m.lease_generation, m.lease_expires_at_ms, m.last_error, m.created_at_ms, o.optimistic_data_json, o.normalized_updates, r.value FROM mutation_queue AS m LEFT JOIN optimistic_layers AS o ON o.mutation_id = m.id LEFT JOIN meta AS r ON r.key = 'mutation-server-failures:' || m.id ORDER BY m.id ASC LIMIT 1";
const ORPHAN_LAYER_SELECT: &str = "SELECT o.mutation_id FROM optimistic_layers AS o LEFT JOIN mutation_queue AS m ON m.id = o.mutation_id WHERE m.id IS NULL LIMIT 1";
const ANY_LAYER_SELECT: &str = "SELECT mutation_id FROM optimistic_layers LIMIT 1";
const CLAIM_SELECT: &str = "SELECT lease_owner, lease_generation FROM mutation_queue WHERE id = ?1";
const REQUIRE_LAYER_SELECT: &str = "SELECT 1 FROM optimistic_layers WHERE mutation_id = ?1";
const QUEUE_DIAGNOSTICS_SELECT: &str = "SELECT COUNT(*), MIN(created_at_ms) FROM mutation_queue";
const OPTIMISTIC_INDEX_DOCUMENT_INSERT: &str = "INSERT INTO optimistic_index_documents (owner_mutation_id, record_key, profile, partition, state, incomplete_kind) VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING id";
const OPTIMISTIC_INDEX_DOCUMENT_DELETE: &str =
    "DELETE FROM optimistic_index_documents WHERE record_key = ?1";
const OPTIMISTIC_INDEX_DOCUMENT_ANY: &str = "SELECT 1 FROM optimistic_index_documents LIMIT 1";
const OPTIMISTIC_EXACT_FACT_INSERT: &str =
    "INSERT INTO optimistic_exact_facts (document_id, attribute, value) VALUES (?1, ?2, ?3)";
const OPTIMISTIC_INTEGER_FACT_INSERT: &str =
    "INSERT INTO optimistic_integer_facts (document_id, attribute, value) VALUES (?1, ?2, ?3)";
const OPTIMISTIC_SORT_FACT_INSERT: &str =
    "INSERT INTO optimistic_sort_facts (document_id, attribute, value) VALUES (?1, ?2, ?3)";
const OPTIMISTIC_UNCERTAINTY_INSERT: &str =
    "INSERT INTO optimistic_uncertain_attributes (document_id, attribute) VALUES (?1, ?2)";
const UNCERTAINTY_ALL_V1: &str = "@macro-cache/optimistic-uncertainty:all:v1";
const UNCERTAINTY_CERTAIN_V1_PREFIX: &str = "@macro-cache/optimistic-uncertainty:certain:v1:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum OptimisticIndexDocumentState {
    Complete = 0,
    Deleted = 1,
    Incomplete = 2,
}

impl TryFrom<i64> for OptimisticIndexDocumentState {
    type Error = TursoStorageError;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Complete),
            1 => Ok(Self::Deleted),
            2 => Ok(Self::Incomplete),
            _ => Err(invariant()),
        }
    }
}

/// Turso-backed implementation of [`Storage`].
///
/// On `wasm32` this value owns the consuming
/// `turso_opfs::ConnectedOpfsSession` capability. It must be consumed with
/// [`Self::try_close`] before OPFS preservation or reset.
/// Native builds own either a filesystem-backed Turso database or a `MemoryIO`
/// database used by conformance tests.
pub struct TursoStorage {
    health: AtomicU8,
    #[cfg(target_arch = "wasm32")]
    session: ConnectedOpfsSession,
    #[cfg(not(target_arch = "wasm32"))]
    database: Arc<Database>,
    /// The session's connection with its prepared statements. Its statements
    /// hold connection references, so closing releases them first.
    connection: Db,
    /// The storage version this open upgraded the file from.
    #[cfg(not(target_arch = "wasm32"))]
    storage_upgraded_from: Option<u32>,
    /// The batch of Mail attachment facts [`Self::write_attachment_facts`]
    /// writes next; `None` once every document has them.
    attachment_facts: std::sync::Mutex<Option<mail_attachments::Position>>,
    #[cfg(all(test, not(target_arch = "wasm32")))]
    fault: Mutex<Option<TestFault>>,
}

impl std::fmt::Debug for TursoStorage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TursoStorage")
            .finish_non_exhaustive()
    }
}

#[cfg(target_arch = "wasm32")]
impl TursoStorage {
    /// Validates or initializes an already connected, OPFS-owned Turso session.
    ///
    /// Initialization failure exposes only a consuming physical-reset
    /// transition. It never exposes the connected or closed OPFS capability,
    /// so incompatible files cannot be preserved accidentally.
    pub fn from_opfs_session(
        session: ConnectedOpfsSession,
        scope: &str,
    ) -> Result<Self, TursoStorageOpenFailure> {
        Self::from_opfs_session_with_outcome(session, scope).map(|(storage, _)| storage)
    }

    /// Validates or initializes an OPFS session and returns its coarse outcome.
    pub fn from_opfs_session_with_outcome(
        session: ConnectedOpfsSession,
        scope: &str,
    ) -> Result<(Self, TursoStorageOpenOutcome), TursoStorageOpenFailure> {
        let fresh = session.disposition() == OpenDisposition::Fresh;
        let wal_flush: driver::WalFlush = {
            let flusher = session.wal_flusher();
            Arc::new(move || flusher.flush().map(|_| ()).map_err(|_| ()))
        };
        let result =
            initialize_deferred(session.connection(), Arc::clone(&wal_flush), scope, fresh);
        match result {
            Ok(initialized) => Ok((
                Self {
                    health: AtomicU8::new(0),
                    connection: Db::cached(session.connection()).with_wal_flush(wal_flush),
                    attachment_facts: std::sync::Mutex::new(initialized.attachment_facts),
                    session,
                },
                if fresh {
                    TursoStorageOpenOutcome::OpenedNew
                } else {
                    TursoStorageOpenOutcome::OpenedExisting
                },
            )),
            Err(error) => Err(TursoStorageOpenFailure { error, session }),
        }
    }

    /// Browser-test-only: whether the open-time checks could be skipped, after
    /// running all of them anyway.
    #[cfg(feature = "browser-test-hooks")]
    #[doc(hidden)]
    pub fn browser_test_run_skippable_open_checks(&self) -> Result<bool, TursoStorageError> {
        let connection = self.connection();
        let fresh_schema = has_fresh_schema(&connection)?;
        validate_frozen_schema(&connection)?;
        validate_statements(&connection)?;
        Ok(fresh_schema)
    }

    /// Browser-test-artifact-only helper used by the storage-control worker.
    #[cfg(feature = "browser-test-hooks")]
    #[doc(hidden)]
    pub fn browser_test_make_namespace_incompatible(&mut self) -> Result<(), TursoStorageError> {
        self.require_healthy()?;
        let connection = self.connection();
        self.latch_result(driver::write_transaction(&connection, driver::Durability::Cache, || {
            require_changed(
                driver::execute(
                    &connection,
                    "UPDATE meta SET value = 'browser-test-incompatible' WHERE key = 'namespace'",
                    Vec::new(),
                )?,
                1,
            )
        }))
    }

    /// Browser-test-artifact-only helper that writes an invalid queue payload.
    #[cfg(feature = "browser-test-hooks")]
    #[doc(hidden)]
    pub fn browser_test_corrupt_queue_payload(&mut self) -> Result<(), TursoStorageError> {
        self.require_healthy()?;
        let connection = self.connection();
        self.latch_result(driver::write_transaction(
            &connection,
            driver::Durability::Cache,
            || {
                require_changed(
                    driver::execute(
                        &connection,
                        QUEUE_INSERT,
                        vec![
                            text("00000000-0000-4000-8000-000000000001"),
                            text("mutation BrowserTestCorrupt { __typename }"),
                            Value::Null,
                            text("{}"),
                            Value::Null,
                            Value::from_i64(0),
                            Value::Null,
                            Value::Null,
                            Value::from_i64(0),
                            Value::Null,
                            Value::Null,
                            Value::from_i64(1),
                        ],
                    )?,
                    1,
                )?;
                let id = mutation_id_from_row(connection.last_insert_rowid())?;
                require_changed(
                    driver::execute(
                        &connection,
                        LAYER_INSERT,
                        vec![
                            Value::from_i64(mutation_id_to_sql(id)?),
                            text("{}"),
                            Value::from_blob(vec![0xff]),
                        ],
                    )?,
                    1,
                )
            },
        ))
    }

    /// Consumes storage and closes Turso into a health-typed OPFS capability.
    ///
    /// Healthy storage may subsequently be preserved or reset. A latched
    /// reset-required storage returns a capability that exposes reset only.
    /// Close failure exposes no recoverable session and requires replacing the
    /// worker before a recovery wipe.
    pub fn try_close(self) -> Result<TursoStorageCloseOutcome, TursoStorageCloseFailure> {
        let latched = self.latched_reason();
        let Self {
            session,
            connection,
            ..
        } = self;
        // After a failed sync the OS may have dropped dirty WAL pages, and a
        // later sync can still succeed, so no copy may move that WAL into the
        // database: the pair closes as reset-required, as `flush_wal` latches.
        let reason = latched.or_else(|| session.flush_wal().err().map(|_| PhysicalResetReason::Io));
        if reason.is_none() {
            // A copy that fails or finds the log busy leaves it as it was.
            connection.checkpoint_before_close();
        }
        connection.release_statements();
        drop(connection);
        let closed = session.try_close().map_err(TursoStorageCloseFailure::new)?;
        Ok(match reason {
            Some(reason) => {
                TursoStorageCloseOutcome::ResetRequired(ResetRequiredTursoStorageClosed {
                    reason,
                    closed,
                })
            }
            None => TursoStorageCloseOutcome::Healthy(HealthyTursoStorageClosed { closed }),
        })
    }

    /// Flushes the WAL when a COMMIT appended to it since the last flush,
    /// making every write so far survive an OS crash or power loss. Returns
    /// whether it flushed. The engine worker calls it once writes go quiet;
    /// durable writes already flushed themselves. A failed flush latches a
    /// reset, as a failed sync inside a COMMIT did: after a failed sync the OS
    /// may drop the dirty pages, so a retry cannot be trusted. The reason is
    /// `Io` because the COMMIT had answered; the shell reopens it the same way
    /// as `TransactionOutcomeUncertain`.
    pub fn flush_wal(&self) -> Result<bool, TursoStorageError> {
        self.require_healthy()?;
        let result = self
            .session
            .flush_wal()
            .map_err(|_| TursoStorageError::reset(PhysicalResetReason::Io));
        self.latch_result(result)
    }

    fn connection(&self) -> Db {
        self.connection.clone()
    }
}

impl TursoStorage {
    fn put_records(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        durability: driver::Durability,
    ) -> Result<(), TursoStorageError> {
        self.require_healthy()?;
        let result = (|| {
            let mut entries = prepare_records(entries)?;
            if entries.is_empty() {
                return Ok(());
            }
            let connection = self.connection();
            driver::write_transaction(&connection, durability, || {
                let mut statement = driver::prepare(&connection, RECORD_UPSERT)?;
                for (index, entry) in entries.iter_mut().enumerate() {
                    let changed = driver::execute_prepared(
                        &mut statement,
                        vec![
                            text(&entry.key.typename),
                            text(&entry.key.id),
                            Value::from_blob(std::mem::take(&mut entry.value)),
                        ],
                    )?;
                    require_changed(changed, 1)?;
                    self.fault_after(TestFaultSite::Put, index)?;
                }
                write_derived_rows(&connection, &entries)
            })
        })();
        self.latch_result(result)
    }
}

/// Mutations still queued in a database of any storage schema version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueuedMutationCount {
    /// The file has a mutation queue holding this many rows.
    Queued(u64),
    /// The file has no mutation queue, so it never held queued work.
    NoQueue,
}

/// Counts queued mutations without validating or changing the metadata.
///
/// Every storage schema version keeps its queue in `mutation_queue` and
/// deletes a row once the mutation settles, so this is safe to call on a
/// database written by an older build before deciding whether to delete it.
#[cfg(target_arch = "wasm32")]
pub fn count_queued_mutations(
    session: &ConnectedOpfsSession,
) -> Result<QueuedMutationCount, TursoStorageError> {
    let connection = Db::uncached(session.connection());
    let count = |sql: &'static str| -> Result<u64, TursoStorageError> {
        let rows = driver::query(&connection, sql, Vec::new())?;
        let [row] = rows.as_slice() else {
            return Err(invariant());
        };
        u64::try_from(required_i64(row, 0)?).map_err(|_| invariant())
    };
    if count("SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name = 'mutation_queue'")?
        == 0
    {
        return Ok(QueuedMutationCount::NoQueue);
    }
    Ok(QueuedMutationCount::Queued(count(
        "SELECT COUNT(*) FROM mutation_queue",
    )?))
}

/// Result of consuming and gracefully closing a browser Turso storage.
#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
pub enum TursoStorageCloseOutcome {
    /// The database remained healthy and may be preserved or reset.
    Healthy(HealthyTursoStorageClosed),
    /// A reset-required reason was latched, so preservation is unavailable.
    ResetRequired(ResetRequiredTursoStorageClosed),
}

/// Closed healthy browser storage that may be preserved or reset.
#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
pub struct HealthyTursoStorageClosed {
    closed: ClosedSession,
}

#[cfg(target_arch = "wasm32")]
impl HealthyTursoStorageClosed {
    /// Preserves the healthy main/WAL pair and returns its still-locked owner.
    pub fn preserve(self) -> Result<OpfsOwner, OpfsError> {
        self.closed.preserve()
    }

    /// Physically resets the healthy main/WAL pair.
    pub async fn reset(self) -> Result<OpfsOwner, TursoStorageResetFailure> {
        self.closed
            .reset()
            .await
            .map_err(TursoStorageResetFailure::from_reset)
    }
}

/// Closed reset-required browser storage that cannot be preserved.
#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
pub struct ResetRequiredTursoStorageClosed {
    reason: PhysicalResetReason,
    closed: ClosedSession,
}

#[cfg(target_arch = "wasm32")]
impl ResetRequiredTursoStorageClosed {
    /// Returns the first reset-required reason latched by this storage.
    pub fn reason(&self) -> PhysicalResetReason {
        self.reason
    }

    /// Returns the still-locked owner with the unhealthy main/WAL pair as it
    /// is, to be wiped once its queue was read.
    pub fn preserve_for_wipe(self) -> Result<OpfsOwner, OpfsError> {
        self.closed.preserve()
    }

    /// Physically resets the unhealthy main/WAL pair.
    pub async fn reset(self) -> Result<OpfsOwner, TursoStorageResetFailure> {
        self.closed
            .reset()
            .await
            .map_err(TursoStorageResetFailure::from_reset)
    }
}

/// A browser close failure that exposes no reusable session capability.
///
/// The worker-local OPFS owner is either already poisoned or becomes poisoned
/// when the retained internal session is dropped. Recovery requires worker
/// replacement followed by the owner's recovery wipe.
#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
pub struct TursoStorageCloseFailure {
    failure: CloseFailure,
}

#[cfg(target_arch = "wasm32")]
impl TursoStorageCloseFailure {
    fn new(failure: CloseFailure) -> Self {
        Self { failure }
    }

    /// Returns the payload-free OPFS error classification.
    pub fn error(&self) -> &OpfsError {
        self.failure.error()
    }

    /// Returns that recovery requires replacing the poisoned worker.
    pub const fn requires_worker_replacement(&self) -> bool {
        true
    }
}

#[cfg(target_arch = "wasm32")]
impl std::fmt::Display for TursoStorageCloseFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.failure.fmt(formatter)
    }
}

#[cfg(target_arch = "wasm32")]
impl std::error::Error for TursoStorageCloseFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.failure)
    }
}

/// A browser reset transition failure that requires worker replacement.
#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
pub struct TursoStorageResetFailure {
    failure: TursoStorageResetFailureInner,
}

#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
enum TursoStorageResetFailureInner {
    Close(CloseFailure),
    Reset(ResetFailure),
}

#[cfg(target_arch = "wasm32")]
impl TursoStorageResetFailure {
    fn from_close(failure: CloseFailure) -> Self {
        Self {
            failure: TursoStorageResetFailureInner::Close(failure),
        }
    }

    fn from_reset(failure: ResetFailure) -> Self {
        Self {
            failure: TursoStorageResetFailureInner::Reset(failure),
        }
    }

    /// Returns the payload-free OPFS error classification.
    pub fn error(&self) -> &OpfsError {
        match &self.failure {
            TursoStorageResetFailureInner::Close(failure) => failure.error(),
            TursoStorageResetFailureInner::Reset(failure) => failure.error(),
        }
    }

    /// Returns that recovery requires replacing the poisoned worker.
    pub const fn requires_worker_replacement(&self) -> bool {
        true
    }
}

#[cfg(target_arch = "wasm32")]
impl std::fmt::Display for TursoStorageResetFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.failure {
            TursoStorageResetFailureInner::Close(failure) => failure.fmt(formatter),
            TursoStorageResetFailureInner::Reset(failure) => failure.fmt(formatter),
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl std::error::Error for TursoStorageResetFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.failure {
            TursoStorageResetFailureInner::Close(failure) => Some(failure),
            TursoStorageResetFailureInner::Reset(failure) => Some(failure),
        }
    }
}

/// A WASM initialization failure that permits only physical reset.
#[cfg(target_arch = "wasm32")]
pub struct TursoStorageOpenFailure {
    error: TursoStorageError,
    session: ConnectedOpfsSession,
}

#[cfg(target_arch = "wasm32")]
impl TursoStorageOpenFailure {
    /// Returns the payload-free storage classification.
    pub fn error(&self) -> TursoStorageError {
        self.error
    }

    /// Consumes the failure, closes Turso, and preserves main and WAL.
    ///
    /// When [`Self::error`] requires a physical reset, the owner must be wiped
    /// before anything but its queue is read. A close failure poisons the
    /// worker-local owner.
    pub fn preserve(self) -> Result<OpfsOwner, OpfsError> {
        let closed = self
            .session
            .try_close()
            .map_err(|failure| failure.error().clone())?;
        closed.preserve()
    }

    /// Consumes the failure, closes Turso, and physically resets main and WAL.
    ///
    /// Neither the connected nor closed session is exposed. Close/reset failure
    /// requires worker replacement before recovery.
    pub async fn reset(self) -> Result<OpfsOwner, TursoStorageResetFailure> {
        let closed = self
            .session
            .try_close()
            .map_err(TursoStorageResetFailure::from_close)?;
        closed
            .reset()
            .await
            .map_err(TursoStorageResetFailure::from_reset)
    }
}

#[cfg(target_arch = "wasm32")]
impl std::fmt::Debug for TursoStorageOpenFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TursoStorageOpenFailure")
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

#[cfg(target_arch = "wasm32")]
impl std::fmt::Display for TursoStorageOpenFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(formatter)
    }
}

#[cfg(target_arch = "wasm32")]
impl std::error::Error for TursoStorageOpenFailure {}

/// Reopenable filesystem-backed Turso database for native hosts.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub struct TursoFileDatabase {
    path: PathBuf,
    turso_path: String,
}

#[cfg(not(target_arch = "wasm32"))]
impl TursoFileDatabase {
    /// Creates a native database owner for `path`.
    pub fn new(path: impl AsRef<Path>) -> Result<Self, TursoStorageError> {
        let path = path.as_ref().to_path_buf();
        let turso_path = path
            .to_str()
            .ok_or(TursoStorageError::InvalidInput)?
            .to_owned();
        Ok(Self { path, turso_path })
    }

    /// Opens this database, validating compatibility and queued writes for `scope`.
    /// Full-file integrity scans are explicit via [`TursoStorage::check_integrity`].
    ///
    /// A database carried forward from a migratable format is compacted first, so
    /// the upgrade also releases the space its dropped records occupied.
    pub fn open(&self, scope: &str) -> Result<TursoStorage, TursoStorageError> {
        self.recover_interrupted_swap()?;
        let fresh = !self.path.exists();
        let (storage, migrated) = self.open_with_outcome(scope, fresh)?;
        if !migrated {
            return Ok(storage);
        }
        self.compact_after_migration(storage, scope)
    }

    fn open_with_outcome(
        &self,
        scope: &str,
        fresh: bool,
    ) -> Result<(TursoStorage, bool), TursoStorageError> {
        let io: Arc<dyn IO> = Arc::new(PlatformIO::new().map_err(TursoStorageError::turso)?);
        open_native_database(io, &self.turso_path, scope, fresh)
    }

    /// Copy the migrated database's small live set into a fresh file and swap it
    /// in. Freed pages are reused but never returned, so without this an upgrade
    /// would keep the previous file size indefinitely.
    ///
    /// Compaction is an optimization on top of an already-committed migration:
    /// every failure falls back to the migrated database, because reporting a
    /// reset-required error here would make `open_or_reset` delete the queued
    /// mutations the migration just preserved. A swap that cannot put the
    /// migrated database back fails the open without asking for a reset.
    fn compact_after_migration(
        &self,
        storage: TursoStorage,
        scope: &str,
    ) -> Result<TursoStorage, TursoStorageError> {
        let compact_path = self.path.with_extension("migrated");
        let _ = remove_native_file(&compact_path);
        let vacuumed = compact_path
            .to_str()
            .ok_or(TursoStorageError::InvalidInput)
            .and_then(|compact_path| {
                driver::execute(
                    &storage.connection(),
                    &UnreportedSql::new(format!("VACUUM INTO {}", sql_literal(compact_path))),
                    Vec::new(),
                )
            })
            .is_ok();
        if !vacuumed {
            let _ = remove_native_file(&compact_path);
            return Ok(storage);
        }
        // The open after the swap finds nothing left to upgrade, so it
        // reports what this open's upgrade did.
        let storage_upgraded_from = storage.storage_upgraded_from;
        // The compacted file is complete; a close failure cannot invalidate it.
        let _ = storage.try_close();
        if self.install_compacted(&compact_path).is_err() {
            let _ = remove_native_file(&compact_path);
            // A restore that failed left the original aside.
            self.recover_interrupted_swap()?;
        }
        let mut reopened = self.open_with_outcome(scope, false)?.0;
        reopened.storage_upgraded_from = storage_upgraded_from;
        Ok(reopened)
    }

    /// Finishes a swap [`Self::install_compacted`] left when a crash stopped
    /// it. Before the compacted file was in place, with no file at the
    /// database's path, it puts back the original: the migrated database,
    /// without which the open would start an empty cache and lose the queued
    /// writes the migration kept. After, it deletes the original, which a
    /// later physical reset would otherwise reopen, with writes that have
    /// settled since queued again. Either step failing fails the open without
    /// asking for a reset, which would delete both files: the next open tries
    /// again.
    fn recover_interrupted_swap(&self) -> Result<(), TursoStorageError> {
        let backup_path = self.path.with_extension("backup");
        if !backup_path.is_file() {
            return Ok(());
        }
        let recovered = if self.path.is_file() {
            match std::fs::remove_file(&backup_path) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            }
        } else {
            std::fs::rename(&backup_path, &self.path)
        };
        recovered.map_err(|_| TursoStorageError::FileOperation)
    }

    /// Move the compacted database into place while keeping the original
    /// recoverable, so an interrupted swap never leaves no database behind.
    fn install_compacted(&self, compact_path: &Path) -> std::io::Result<()> {
        let backup_path = self.path.with_extension("backup");
        for suffix in COMPANION_SUFFIXES {
            let _ = std::fs::remove_file(companion_path(&backup_path, suffix));
        }
        std::fs::rename(&self.path, &backup_path)?;
        let mut installed = Ok(());
        for suffix in COMPANION_SUFFIXES {
            let source = companion_path(compact_path, suffix);
            if !source.exists() {
                continue;
            }
            if let Err(error) = std::fs::rename(source, companion_path(&self.path, suffix)) {
                installed = Err(error);
                break;
            }
        }
        match installed {
            Ok(()) => {
                // The compacted file is installed; the original is disposable now.
                for suffix in COMPANION_SUFFIXES {
                    let _ = std::fs::remove_file(companion_path(&backup_path, suffix));
                }
                Ok(())
            }
            Err(error) => {
                // Restore the migrated original so the next open still sees it.
                for suffix in COMPANION_SUFFIXES {
                    let _ = std::fs::remove_file(companion_path(&self.path, suffix));
                    let backup = companion_path(&backup_path, suffix);
                    if backup.exists() {
                        let _ = std::fs::rename(backup, companion_path(&self.path, suffix));
                    }
                }
                Err(error)
            }
        }
    }

    /// Opens this database, physically replacing incompatible or uncertain
    /// storage before retrying once.
    pub fn open_or_reset(&self, scope: &str) -> Result<TursoStorage, TursoStorageError> {
        match self.open(scope) {
            Ok(storage) => Ok(storage),
            Err(error) if error.requires_physical_reset() => {
                self.physical_reset()?;
                self.open(scope)
            }
            Err(error) => Err(error),
        }
    }

    /// Deletes the native main and WAL files after all connections are
    /// closed, and any original a compaction swap left aside, so the next
    /// open starts empty.
    pub fn physical_reset(&self) -> Result<(), TursoStorageError> {
        remove_native_file(&self.path.with_extension("backup"))?;
        remove_native_file(&self.path)?;
        let wal_path = PathBuf::from(format!("{}-wal", self.turso_path));
        remove_native_file(&wal_path)
    }
}

/// Main, WAL, and shared-memory files that belong to one native database path.
#[cfg(not(target_arch = "wasm32"))]
const COMPANION_SUFFIXES: [&str; 3] = ["", "-wal", "-shm"];

/// `path`, `path-wal`, or `path-shm` for a native database path.
#[cfg(not(target_arch = "wasm32"))]
fn companion_path(path: &Path, suffix: &str) -> PathBuf {
    let mut value = path.as_os_str().to_owned();
    value.push(suffix);
    PathBuf::from(value)
}

#[cfg(not(target_arch = "wasm32"))]
fn remove_native_file(path: &Path) -> Result<(), TursoStorageError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err(TursoStorageError::reset(PhysicalResetReason::Io)),
    }
}

/// Pages the native connection keeps in Turso's page cache, about 31 MiB at the
/// default 4 KiB page size.
///
/// Turso's native default is 2,000 pages. On a large database a typed search
/// reads a browse index of nearly that many pages, and a Home refresh touches more, so
/// each evicted the other's pages and read them back from the file on the next
/// call. Clean pages past the cap are read again; dirty ones spill to the WAL,
/// which native Turso does by default.
#[cfg(not(target_arch = "wasm32"))]
const NATIVE_PAGE_CACHE_PAGES: i64 = 8_000;

#[cfg(not(target_arch = "wasm32"))]
fn open_native_database(
    io: Arc<dyn IO>,
    path: &str,
    scope: &str,
    fresh: bool,
) -> Result<(TursoStorage, bool), TursoStorageError> {
    let database = Database::open(io, path, OpenOptions::new(Arc::new(SqliteDialect)))
        .map_err(TursoStorageError::turso)
        .map_err(|error| if fresh { error } else { error.initialization() })?;
    let connection = database
        .connect()
        .map_err(TursoStorageError::turso)
        .map_err(|error| if fresh { error } else { error.initialization() })?;
    // Natively, Turso's default puts every ephemeral table and spilled sort in
    // a new temporary directory and file, several syscalls and a page write
    // each, and one filtered read can open several. The browser build always
    // keeps them in memory; the native build now does the same.
    connection.set_temp_store(TempStore::Memory);
    if let Err(error) = connection.execute(format!("PRAGMA cache_size = {NATIVE_PAGE_CACHE_PAGES}"))
    {
        if connection.close().is_err() {
            return Err(TursoStorageError::reset(
                PhysicalResetReason::TransactionOutcomeUncertain,
            ));
        }
        let error = TursoStorageError::turso(error);
        return Err(if fresh { error } else { error.initialization() });
    }
    let initialized = match initialize(
        &Db::uncached(connection.clone()),
        scope,
        fresh,
        OlderStorage::Upgrade,
    ) {
        Ok(initialized) => initialized,
        Err(error) => {
            if connection.close().is_err() {
                return Err(TursoStorageError::reset(
                    PhysicalResetReason::TransactionOutcomeUncertain,
                ));
            }
            return Err(error);
        }
    };
    Ok((
        TursoStorage {
            health: AtomicU8::new(0),
            database,
            connection: Db::cached(connection),
            storage_upgraded_from: initialized.storage_upgraded_from,
            attachment_facts: std::sync::Mutex::new(initialized.attachment_facts),
            #[cfg(all(test, not(target_arch = "wasm32")))]
            fault: Mutex::new(None),
        },
        initialized.format_migrated,
    ))
}

/// Reopenable Turso `MemoryIO` database used by native conformance tests.
#[cfg(not(target_arch = "wasm32"))]
pub struct TursoMemoryDatabase {
    path: String,
    state: Mutex<MemoryDatabaseState>,
}

#[cfg(not(target_arch = "wasm32"))]
struct MemoryDatabaseState {
    io: Arc<MemoryIO>,
    initialized: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl TursoMemoryDatabase {
    /// Creates an isolated, initially fresh in-memory physical database.
    pub fn new(database_path: impl Into<String>) -> Self {
        Self {
            path: database_path.into(),
            state: Mutex::new(MemoryDatabaseState {
                io: Arc::new(MemoryIO::new()),
                initialized: false,
            }),
        }
    }

    /// Opens and initializes or validates this in-memory database for `scope`.
    pub fn open(&self, scope: &str) -> Result<TursoStorage, TursoStorageError> {
        let (io, fresh) = {
            let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            (state.io.clone(), !state.initialized)
        };
        let io_trait: Arc<dyn IO> = io;
        let (storage, _) = open_native_database(io_trait, &self.path, scope, fresh)?;
        if fresh {
            self.state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .initialized = true;
        }
        Ok(storage)
    }

    /// Replaces the complete in-memory main/WAL store with a fresh one.
    ///
    /// Callers must first consume and close every storage opened from this
    /// database. This models the owner-level physical reset used by OPFS.
    pub fn physical_reset(&self) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.io = Arc::new(MemoryIO::new());
        state.initialized = false;
    }
}

/// Health-typed result of consuming a native conformance-test storage.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TursoStorageCloseOutcome {
    /// The native test database remained healthy.
    Healthy,
    /// The native test database must be physically replaced before reopening.
    ResetRequired(PhysicalResetReason),
}

#[cfg(not(target_arch = "wasm32"))]
impl TursoStorage {
    /// Opens a one-use isolated Turso `MemoryIO` database.
    pub fn open_in_memory(scope: &str) -> Result<Self, TursoStorageError> {
        static NEXT_MEMORY_DATABASE: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(1);
        let id = NEXT_MEMORY_DATABASE.fetch_add(1, Ordering::Relaxed);
        TursoMemoryDatabase::new(format!("cache-turso-memory-{id}.db")).open(scope)
    }

    /// Consumes and explicitly closes the native Turso connection.
    pub fn try_close(self) -> Result<TursoStorageCloseOutcome, TursoStorageError> {
        let reason = self.latched_reason();
        if reason.is_none() {
            self.connection.checkpoint_before_close();
        }
        self.connection.release_statements();
        self.connection.close().map_err(|_| {
            TursoStorageError::reset(PhysicalResetReason::TransactionOutcomeUncertain)
        })?;
        drop(self.connection);
        drop(self.database);
        Ok(match reason {
            Some(reason) => TursoStorageCloseOutcome::ResetRequired(reason),
            None => TursoStorageCloseOutcome::Healthy,
        })
    }

    fn connection(&self) -> Db {
        self.connection.clone()
    }

    /// Flushes the WAL with `flush` after each durable write, as the browser's
    /// connection does.
    #[cfg(test)]
    pub(crate) fn set_wal_flush(&mut self, flush: driver::WalFlush) {
        self.connection = self.connection.clone().with_wal_flush(flush);
    }

    /// The storage version this open upgraded the file from, when an older
    /// build wrote it (`storage/migration.rs`); `None` when it was already
    /// current or new.
    #[must_use]
    pub fn upgraded_from_storage_version(&self) -> Option<u32> {
        self.storage_upgraded_from
    }
}

impl TursoStorage {
    /// Brings the stored records and queued writes to `incoming`, this
    /// build's GraphQL schema, whose index projections read `inputs`, and
    /// returns the schema an engine over this storage runs with
    /// (`storage/schema_store.rs`). Run it once after opening, before the
    /// engine. `unrecorded` says what wrote a cache that stores no schema.
    pub fn adopt_schema(
        &self,
        incoming: &Arc<cache_core::meta::Schema>,
        inputs: &cache_core::schema_change::ProjectionInputs,
        unrecorded: Unrecorded,
    ) -> Result<SchemaAdoption, TursoStorageError> {
        self.require_healthy()?;
        self.latch_result(schema_store::adopt(
            &self.connection,
            incoming,
            inputs,
            &unrecorded,
        ))
    }

    /// Records that the engine over this storage now runs with `merged`: the
    /// schema [`Self::adopt_schema`] returned with what `incoming`, another
    /// webview's build, added to it.
    pub fn record_schema(
        &self,
        merged: &cache_core::meta::Schema,
        incoming: &cache_core::meta::Schema,
    ) -> Result<(), TursoStorageError> {
        self.require_healthy()?;
        self.latch_result(schema_store::record(&self.connection, merged, incoming))
    }
}

impl TursoStorage {
    /// Copies the WAL into the database file once it holds 500 frames or more,
    /// the checkpoint Turso otherwise runs inside the COMMIT that takes it past
    /// 1,000. Run it between requests, never inside one; it reports whether it
    /// ran and how many frames it copied. A host that never calls it keeps
    /// Turso's own checkpoint.
    ///
    /// On a connection with Turso's own checkpoint off (the browser's), the
    /// storage copies the WAL itself: here from 4,000 frames, starting the
    /// log over, and after any COMMIT that takes it to 10,000.
    ///
    /// A failure is never a reset: like Turso's own checkpoint, it leaves the
    /// WAL whole, and the next call tries again.
    pub fn checkpoint_if_due(&self) -> Result<WalCheckpoint, TursoStorageError> {
        self.require_healthy()?;
        let due = if self.connection.owns_checkpoints() {
            driver::OWNED_CHECKPOINT_DUE_FRAMES
        } else {
            driver::CHECKPOINT_DUE_FRAMES
        };
        self.connection.checkpoint_over(due)
    }

    /// Writes the next batch of the Mail attachment facts a cache stored
    /// before it had them (`storage/mail_attachments.rs`), in a transaction of
    /// its own: at most 64 threads' documents, or the Mail shadows, whose
    /// kinds it marks uncertain (the open writes the queued writes' Mail
    /// documents). Run it
    /// between requests, or before reading a page that reads the facts as
    /// evidence ([`PredicateIndexStorage::finish_backfill`]), until it reports
    /// [`AttachmentFactsStep::done`]; until then the storage reports the
    /// attribute as backfilling ([`PredicateIndexStorage::backfilling`]), so
    /// hosts answer the lists that read it from the server, and after it while
    /// a shadow the last batch marked is left
    /// ([`PredicateIndexStorage::doubted_shadows`]). Later calls write nothing,
    /// unless they find no marked shadow left: then they record the facts
    /// written. A failed batch writes nothing, and the next call tries it
    /// again.
    pub fn write_attachment_facts(&self) -> Result<AttachmentFactsStep, TursoStorageError> {
        self.require_healthy()?;
        let mut position = self
            .attachment_facts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(at) = *position else {
            return Ok(AttachmentFactsStep {
                documents: 0,
                done: true,
            });
        };
        let step = if at == mail_attachments::Position::Doubted
            && !self
                .latch_result(mail_attachments::doubted(&self.connection))?
                .is_empty()
        {
            mail_attachments::Step {
                next: Some(at),
                documents: 0,
            }
        } else {
            self.latch_result(driver::write_transaction(
                &self.connection,
                driver::Durability::Cache,
                || {
                    let step = mail_attachments::step(&self.connection, at)?;
                    derived_sorts::save_attachment_position(&self.connection, step.next)?;
                    Ok(step)
                },
            ))?
        };
        *position = step.next;
        Ok(AttachmentFactsStep {
            documents: step.documents,
            done: step
                .next
                .is_none_or(|next| next == mail_attachments::Position::Doubted),
        })
    }

    /// Whether [`Self::write_attachment_facts`] has batches left to write.
    pub fn attachment_facts_pending(&self) -> bool {
        self.attachment_facts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some_and(|at| at != mail_attachments::Position::Doubted)
    }

    /// The end of the WAL. A caller that computed something from storage
    /// compares two positions to learn whether anything was committed to the
    /// file in between, through this connection or another.
    pub fn wal_position(&self) -> Result<WalPosition, TursoStorageError> {
        self.require_healthy()?;
        self.connection.wal_position()
    }

    fn latched_reason(&self) -> Option<PhysicalResetReason> {
        let code = self.health.load(Ordering::Acquire);
        PhysicalResetReason::from_latch_code(code)
            .or_else(|| (code != 0).then_some(PhysicalResetReason::TransactionOutcomeUncertain))
    }

    fn require_healthy(&self) -> Result<(), TursoStorageError> {
        self.latched_reason()
            .map_or(Ok(()), |reason| Err(TursoStorageError::reset(reason)))
    }

    /// Writes a mutation, its layer and its shadows inside the caller's
    /// transaction.
    fn upsert_in_transaction(
        &self,
        connection: &Db,
        entry: &NewQueuedMutation,
        mutation_values: Vec<Value>,
        updates: Vec<u8>,
        now_ms: i64,
        reconciliation: OptimisticUpsertReconciliation,
    ) -> Result<MutationUpsertResult, TursoStorageError> {
        if let Some(expected) = &reconciliation.expected_queue
            && !queue_snapshot_matches(connection, expected)?
        {
            return Err(TursoStorageError::InvalidInput);
        }
        let collision = driver::query(
            connection,
            "SELECT m.id, m.lease_expires_at_ms, m.attempt_count, o.optimistic_data_json FROM mutation_queue m JOIN optimistic_layers o ON o.mutation_id = m.id WHERE m.uuid = ?1 AND m.superseded = 0",
            vec![text(&entry.uuid.to_string())],
        )?;
        let kind = match collision.as_slice() {
            [] => MutationUpsertKind::Inserted,
            [row] if row.len() == 4 => {
                let existing = mutation_id_from_row(required_i64(row, 0)?)?;
                if cache_core::queue::collision_stays_active(
                    nullable_i64(row, 1)?,
                    now_ms,
                    required_i64(row, 2)? > 0,
                    &required_text(row, 3)?,
                ) {
                    require_changed(
                        driver::execute(
                            connection,
                            "UPDATE mutation_queue SET superseded = 1 WHERE id = ?1 AND superseded = 0",
                            vec![Value::from_i64(mutation_id_to_sql(existing)?)],
                        )?,
                        1,
                    )?;
                    MutationUpsertKind::AppendedAfterActive {
                        active_id: existing,
                    }
                } else {
                    require_changed(
                        driver::execute(
                            connection,
                            "DELETE FROM mutation_queue WHERE id = ?1 AND superseded = 0",
                            vec![Value::from_i64(mutation_id_to_sql(existing)?)],
                        )?,
                        1,
                    )?;
                    mutation_retry::remove(connection, mutation_id_to_sql(existing)?)?;
                    MutationUpsertKind::ReplacedPending {
                        removed_id: existing,
                    }
                }
            }
            _ => return Err(invariant()),
        };
        self.fault_after(TestFaultSite::Enqueue, 0)?;
        require_changed(
            driver::execute(connection, QUEUE_INSERT, mutation_values)?,
            1,
        )?;
        let id = mutation_id_from_row(connection.last_insert_rowid())?;
        mutation_retry::save(
            connection,
            mutation_id_to_sql(id)?,
            entry.mutation.server_failure_count,
        )?;
        self.fault_after(TestFaultSite::Enqueue, 1)?;
        require_changed(
            driver::execute(
                connection,
                LAYER_INSERT,
                vec![
                    Value::from_i64(mutation_id_to_sql(id)?),
                    text(&entry.optimistic.optimistic_data_json),
                    Value::from_blob(updates),
                ],
            )?,
            1,
        )?;
        self.fault_after(TestFaultSite::Enqueue, 2)?;
        write_upsert_shadow_reconciliation(connection, id, reconciliation, |index| {
            self.fault_after(TestFaultSite::Enqueue, index + 3)
        })?;
        Ok(MutationUpsertResult { id, kind })
    }

    fn latch_result<T>(
        &self,
        result: Result<T, TursoStorageError>,
    ) -> Result<T, TursoStorageError> {
        match result {
            Err(TursoStorageError::PhysicalResetRequired(reason)) => {
                let _ = self.health.compare_exchange(
                    0,
                    reason.latch_code(),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
                Err(TursoStorageError::reset(reason))
            }
            result => result,
        }
    }
}

impl Storage for TursoStorage {
    type Error = TursoStorageError;

    /// The end of the WAL, which every commit to the file moves.
    fn write_position(&self) -> Option<cache_core::store::WritePosition> {
        self.wal_position().ok().map(Into::into)
    }

    async fn projection_keys(
        &self,
        typename: &str,
        after_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        self.require_healthy()?;
        let mut keys = Vec::new();
        driver::query_each(
            &self.connection(),
            if after_id.is_some() {
                "SELECT record_key FROM index_documents WHERE record_key > ?1 AND record_key < ?2 ORDER BY record_key LIMIT ?3"
            } else {
                "SELECT record_key FROM index_documents WHERE record_key >= ?1 AND record_key < ?2 ORDER BY record_key LIMIT ?3"
            },
            vec![
                text(&format!("{typename}:{}", after_id.unwrap_or_default())),
                text(&format!("{typename};")),
                Value::from_i64(limit.min(500) as i64),
            ],
            |row| {
                let Some(Value::Text(key)) = row.get_values().next() else {
                    return Err(invariant());
                };
                keys.push(EntityKey(key.to_string().into()));
                Ok(())
            },
        )?;
        Ok(keys)
    }

    async fn record_keys(
        &self,
        typename: &str,
        after_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        self.require_healthy()?;
        let mut keys = Vec::new();
        driver::query_each(
            &self.connection(),
            if after_id.is_some() {
                "SELECT id FROM records WHERE __typename = ?1 AND id > ?2 ORDER BY id LIMIT ?3"
            } else {
                "SELECT id FROM records WHERE __typename = ?1 AND id >= ?2 ORDER BY id LIMIT ?3"
            },
            vec![
                text(typename),
                text(after_id.unwrap_or_default()),
                Value::from_i64(limit.min(500) as i64),
            ],
            |row| {
                let Some(Value::Text(id)) = row.get_values().next() else {
                    return Err(invariant());
                };
                keys.push(EntityKey(format!("{typename}:{id}").into()));
                Ok(())
            },
        )?;
        Ok(keys)
    }

    async fn scan_contact_records(
        &self,
        after: Option<&str>,
        limit: usize,
        mut visit: impl FnMut(&EntityKey<'_>, &Record) + maybe_send::MaybeSend,
    ) -> Result<Option<String>, Self::Error> {
        self.require_healthy()?;
        if limit == 0 || limit > cache_core::people::MAX_PEOPLE_BATCH {
            return Err(TursoStorageError::InvalidInput);
        }
        let mut last = None;
        let mut count = 0;
        let mut more = false;
        let mut key_buffer = String::new();
        let sql = if after.is_some() {
            "SELECT id, value FROM records WHERE __typename = 'GraphqlContact' AND id > ? ORDER BY id LIMIT ?"
        } else {
            "SELECT id, value FROM records WHERE __typename = 'GraphqlContact' AND id >= ? ORDER BY id LIMIT ?"
        };
        let result = driver::query_each(
            &self.connection(),
            sql,
            vec![
                text(after.unwrap_or("")),
                Value::from_i64(i64::try_from(limit + 1).map_err(|_| invariant())?),
            ],
            |row| {
                if count == limit {
                    more = true;
                    return Ok(());
                }
                let mut values = row.get_values();
                let (Some(Value::Text(id)), Some(Value::Blob(value)), None) =
                    (values.next(), values.next(), values.next())
                else {
                    return Err(invariant());
                };
                let key = RecordKey::borrow_entity("GraphqlContact", id.as_str(), &mut key_buffer)?;
                let record = decode_record(value).map_err(|_| invariant())?;
                visit(&key, &record);
                last = Some(id.as_str().to_owned());
                count += 1;
                Ok(())
            },
        );
        self.latch_result(result)?;
        Ok(if more { last } else { None })
    }

    async fn read_people_sql(
        &self,
        viewer: &str,
        plan: &cache_core::people::sql::PeopleSqlPlan,
    ) -> Result<cache_core::people::sql::PeopleSqlResult, Self::Error> {
        self.require_healthy()?;
        self.latch_result(people_sql::read(&self.connection(), viewer, plan))
    }

    async fn get_batch(&self, keys: &[EntityKey<'_>]) -> Result<Vec<Option<Record>>, Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            let keys = keys
                .iter()
                .map(RecordKey::from_entity)
                .collect::<Result<Vec<_>, _>>()?;
            if keys.is_empty() {
                return Ok(Vec::new());
            }
            let connection = self.connection();
            driver::read_transaction(&connection, || record_batch::read(&connection, &keys))
        })();
        self.latch_result(result)
    }

    async fn put_batch(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<(), Self::Error> {
        self.put_records(entries, driver::Durability::Cache)
    }

    async fn put_batch_durable(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<(), Self::Error> {
        self.put_records(entries, driver::Durability::Durable)
    }

    async fn put_batch_with_projections(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.put_encoded_with_projections(|| prepare_records(entries), projections, None)
    }

    async fn put_records_with_projections(
        &mut self,
        entries: &[(EntityKey<'static>, Record)],
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.put_encoded_with_projections(
            || prepare_records(entries.iter().map(|(key, record)| (key, record))),
            projections,
            None,
        )
    }

    async fn load_channel_guard(
        &self,
        query: &ChannelGuardQuery,
    ) -> Result<ChannelGuard, Self::Error> {
        self.channel_guard(query)
    }

    async fn load_channel_entries(
        &self,
        channel_id: &str,
        entries: ChannelEntries<'_>,
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        self.channel_entries(channel_id, entries)
    }

    async fn put_channel_records(
        &mut self,
        entries: &[(EntityKey<'static>, Record)],
        projections: Vec<ProjectionMutation>,
        channel: &ChannelWrite,
    ) -> Result<(), Self::Error> {
        self.put_encoded_with_projections(
            || prepare_records(entries.iter().map(|(key, record)| (key, record))),
            projections,
            Some(channel),
        )
    }

    async fn delete_batch(&mut self, keys: &[EntityKey<'static>]) -> Result<(), Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            let keys = keys
                .iter()
                .map(RecordKey::from_entity)
                .collect::<Result<Vec<_>, _>>()?;
            if keys.is_empty() {
                return Ok(());
            }
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Cache, || {
                let mut record_statement = driver::prepare(&connection, RECORD_DELETE)?;
                let mut search_rowid_statement = driver::prepare(&connection, SEARCH_ROWID)?;
                let mut search_delete_statement = driver::prepare(&connection, SEARCH_DELETE)?;
                for (index, key) in keys.iter().enumerate() {
                    let changed = driver::execute_prepared(
                        &mut record_statement,
                        vec![text(&key.typename), text(&key.id)],
                    )?;
                    if !(0..=1).contains(&changed) {
                        return Err(invariant());
                    }
                    delete_search_document(
                        &mut search_rowid_statement,
                        &mut search_delete_statement,
                        SearchProfile::QuickAccessV1,
                        key,
                    )?;
                    self.fault_after(TestFaultSite::Delete, index)?;
                }
                calendar::delete_ranges(&connection, &keys)?;
                sync::delete_members(&connection, &keys)?;
                channel_timeline::delete_rows(&connection, &keys)?;
                people_sql::delete(&connection, &keys)
            })
        })();
        self.latch_result(result)
    }

    async fn visit_search_documents(
        &self,
        profile: SearchProfile,
        bucket: &str,
        query: &SearchQuery,
        mut visit: impl FnMut(SearchDocumentRef<'_>) + maybe_send::MaybeSend,
    ) -> Result<(), Self::Error> {
        self.require_healthy()?;
        let (sql, values) = search::statement(profile, bucket);
        let mut key = String::new();
        let result = driver::query_each(&self.connection(), sql, values, |row| {
            search::visit_row(row, profile, query, &mut key, &mut visit)
        });
        self.latch_result(result)
    }

    async fn visit_name_search(
        &self,
        read: &mut cache_core::people::name_search::reader::NameSearchRead<'_>,
    ) -> Result<(), Self::Error> {
        self.require_healthy()?;
        self.latch_result(name_search::read(&self.connection(), read))
    }

    async fn visit_contact_records(
        &self,
        query: &SearchQuery,
        mut visit: impl FnMut(&EntityKey<'_>, &Record) + maybe_send::MaybeSend,
    ) -> Result<(), Self::Error> {
        self.require_healthy()?;
        let (sql, values) = search::statement_with_base(
            contact_search::LOAD,
            SearchProfile::QuickAccessV1,
            "person",
            query,
        );
        let mut key_buffer = String::new();
        let result = driver::query_each(&self.connection(), &sql, values, |row| {
            let mut values = row.get_values();
            let (Some(Value::Text(typename)), Some(Value::Text(id)), Some(Value::Blob(blob)), None) =
                (values.next(), values.next(), values.next(), values.next())
            else {
                return Err(TursoStorageError::reset(PhysicalResetReason::Corruption));
            };
            let key = RecordKey::borrow_entity(typename.as_str(), id.as_str(), &mut key_buffer)?;
            let record = decode_record(blob)
                .map_err(|_| TursoStorageError::reset(PhysicalResetReason::Codec))?;
            visit(&key, &record);
            Ok(())
        });
        self.latch_result(result)
    }

    async fn browse_search_documents(
        &self,
        profile: SearchProfile,
        bucket: &str,
        after: Option<&SearchCursor>,
        limit: usize,
    ) -> Result<Vec<SearchDocument>, Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            if limit == 0 {
                return Ok(Vec::new());
            }
            let limit = i64::try_from(limit).map_err(|_| TursoStorageError::InvalidInput)?;
            let connection = self.connection();
            let rows = match after {
                Some(cursor) => {
                    let cursor_key = RecordKey::from_entity(&cursor.record_key)?;
                    driver::query(
                        &connection,
                        SEARCH_BROWSE_AFTER,
                        vec![
                            text(profile.as_str()),
                            text(bucket),
                            Value::from_i64(cursor.timestamp_ms),
                            text(&cursor_key.typename),
                            text(&cursor_key.id),
                            Value::from_i64(limit),
                        ],
                    )?
                }
                None => driver::query(
                    &connection,
                    SEARCH_BROWSE,
                    vec![text(profile.as_str()), text(bucket), Value::from_i64(limit)],
                )?,
            };
            rows.into_iter()
                .map(|row| parse_search_document(&row, profile))
                .collect()
        })();
        self.latch_result(result)
    }

    async fn upsert_mutation_with_shadow(
        &mut self,
        entry: NewQueuedMutation,
        now_ms: i64,
        reconciliation: OptimisticUpsertReconciliation,
    ) -> Result<MutationUpsertResult, Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            reconciliation
                .validate()
                .map_err(|_| TursoStorageError::InvalidInput)?;
            let mutation_values = mutation_values(&entry)?;
            let updates = encode_record_updates(&entry.optimistic.normalized_updates);
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Durable, || {
                self.upsert_in_transaction(
                    &connection,
                    &entry,
                    mutation_values,
                    updates,
                    now_ms,
                    reconciliation,
                )
            })
        })();
        self.latch_result(result)
    }

    /// One transaction, so one durable flush, for the upsert and its claim.
    async fn upsert_mutation_and_claim(
        &mut self,
        entry: NewQueuedMutation,
        now_ms: i64,
        reconciliation: OptimisticUpsertReconciliation,
        claim: MutationClaimRequest,
    ) -> Result<cache_core::store::UpsertAndClaim<Self::Error>, Self::Error> {
        self.require_healthy()?;
        let alone = reconciliation.clone();
        let mut claim_failure = None;
        let result = (|| {
            reconciliation
                .validate()
                .map_err(|_| TursoStorageError::InvalidInput)?;
            let mutation_values = mutation_values(&entry)?;
            let updates = encode_record_updates(&entry.optimistic.normalized_updates);
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Durable, || {
                let upsert = self.upsert_in_transaction(
                    &connection,
                    &entry,
                    mutation_values,
                    updates,
                    now_ms,
                    reconciliation,
                )?;
                match self
                    .fault_after(TestFaultSite::Claim, 0)
                    .and_then(|()| claim_head(&connection, &claim))
                {
                    Ok(claimed) => Ok((upsert, claimed)),
                    Err(error) => {
                        // Roll the upsert back with it; it is written alone below.
                        claim_failure = Some(error);
                        Err(TursoStorageError::Database)
                    }
                }
            })
        })();
        match (result, claim_failure) {
            (Ok((upsert, claimed)), _) => Ok((upsert, Ok(claimed))),
            // A failed claim whose rollback went through does not cost the
            // upsert: write it on its own, as the separate calls would have,
            // and report the claim under it. A failed rollback is a reset,
            // and the enqueue is not acknowledged.
            (Err(TursoStorageError::Database), Some(claim_error)) => {
                let upsert = self
                    .upsert_mutation_with_shadow(entry, now_ms, alone)
                    .await?;
                Ok((upsert, self.latch_result(Err(claim_error))))
            }
            (Err(error), _) => self.latch_result(Err(error)),
        }
    }

    async fn load_projection_states(
        &self,
        keys: &[PredicateRecordKey],
    ) -> Result<Vec<Option<ProjectionState>>, Self::Error> {
        self.require_healthy()?;
        let connection = self.connection();
        let result =
            driver::read_transaction(&connection, || load_projection_states(&connection, keys));
        self.latch_result(result)
    }

    async fn load_optimistic_projections(
        &self,
        keys: &[PredicateRecordKey],
    ) -> Result<Vec<Option<EffectiveOptimisticProjection>>, Self::Error> {
        self.require_healthy()?;
        let connection = self.connection();
        let result = driver::read_transaction(&connection, || {
            load_optimistic_projections(&connection, keys)
        });
        self.latch_result(result)
    }

    async fn replace_optimistic_layers(
        &mut self,
        layers: &[(MutationId, PersistedOptimisticLayer)],
        affected_projection_keys: &[predicate_index::RecordKey],
        projections: &[predicate_index::EffectiveOptimisticProjection],
    ) -> Result<(), Self::Error> {
        self.require_healthy()?;
        let connection = self.connection();
        // The layers belong to queued mutations, which a crash must not take
        // back to their old data.
        let result = driver::write_transaction(&connection, driver::Durability::Durable, || {
            for (id, layer) in layers {
                let id = mutation_id_to_sql(*id)?;
                driver::execute(
                    &connection,
                    "UPDATE optimistic_layers SET optimistic_data_json = ?2, normalized_updates = ?3 WHERE mutation_id = ?1",
                    vec![
                        Value::from_i64(id),
                        text(&layer.optimistic_data_json),
                        Value::from_blob(encode_record_updates(&layer.normalized_updates)),
                    ],
                )?;
            }
            for key in affected_projection_keys {
                delete_optimistic_projection(&connection, key)?;
            }
            for projection in projections {
                insert_optimistic_projection(
                    &connection,
                    mutation_id_to_sql(projection.owner)?,
                    projection.state.clone(),
                    projection.uncertainty.clone(),
                )?;
            }
            Ok(())
        });
        self.latch_result(result)
    }

    async fn load_mutation_queue(&self) -> Result<Vec<QueuedMutation>, Self::Error> {
        self.require_healthy()?;
        let result = {
            let connection = self.connection();
            driver::read_transaction(&connection, || {
                let rows = driver::query(&connection, QUEUE_SELECT, Vec::new())?;
                let mut queue = Vec::with_capacity(rows.len());
                for row in rows {
                    let parsed = parse_queue_row(&row)?;
                    let optimistic = parsed.optimistic.ok_or_else(invariant)?;
                    queue.push(QueuedMutation {
                        id: parsed.id,
                        uuid: parsed.uuid,
                        superseded: parsed.superseded,
                        mutation: parsed.mutation,
                        optimistic,
                    });
                }
                if !driver::query(&connection, ORPHAN_LAYER_SELECT, Vec::new())?.is_empty() {
                    return Err(invariant());
                }
                Ok(queue)
            })
        };
        self.latch_result(result)
    }

    async fn queue_diagnostics(&self) -> Result<QueueDiagnostics, Self::Error> {
        self.require_healthy()?;
        // Diagnostics are deliberately outside a transaction and outside the
        // health latch. A failed observation must never alter cache recovery.
        self.fault_after(TestFaultSite::Diagnostics, 0)?;
        let connection = self.connection();
        let rows = driver::query(&connection, QUEUE_DIAGNOSTICS_SELECT, Vec::new())?;
        let [row] = rows.as_slice() else {
            return Err(invariant());
        };
        if row.len() != 2 {
            return Err(invariant());
        }
        let depth = u64::try_from(required_i64(row, 0)?).map_err(|_| invariant())?;
        let oldest_created_at_ms = nullable_i64(row, 1)?;
        if (depth == 0) != oldest_created_at_ms.is_none() {
            return Err(invariant());
        }
        Ok(QueueDiagnostics {
            availability: QueueDiagnosticsAvailability::Available,
            depth,
            oldest_created_at_ms,
        })
    }

    async fn claim_next_mutation(
        &mut self,
        request: MutationClaimRequest,
    ) -> Result<Option<ClaimedMutation>, Self::Error> {
        self.require_healthy()?;
        let result = {
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Durable, || {
                claim_head(&connection, &request)
            })
        };
        self.latch_result(result)
    }

    async fn defer_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        next_attempt_at_ms: i64,
        error: String,
        server_failure: bool,
    ) -> Result<bool, Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            let id = mutation_id_to_sql(id)?;
            let generation = generation_to_sql(claim.generation)?;
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Durable, || {
                let changed = driver::execute(
                    &connection,
                    "UPDATE mutation_queue SET next_attempt_at_ms = ?4, lease_owner = NULL, lease_expires_at_ms = NULL, last_error = ?5 WHERE id = ?1 AND lease_owner = ?2 AND lease_generation = ?3",
                    vec![
                        Value::from_i64(id),
                        text(&claim.owner),
                        Value::from_i64(generation),
                        Value::from_i64(next_attempt_at_ms),
                        text(&error),
                    ],
                )?;
                let accepted = changed_to_bool(changed)?;
                if accepted && server_failure {
                    mutation_retry::increment(&connection, id)?;
                }
                Ok(accepted)
            })
        })();
        self.latch_result(result)
    }

    async fn complete_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<bool, Self::Error> {
        self.complete_mutation_with_projections(id, claim, entries, Vec::new())
            .await
    }

    async fn complete_mutation_with_projections(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<bool, Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            let sql_id = mutation_id_to_sql(id)?;
            generation_to_sql(claim.generation)?;
            let entries = prepare_records(entries)?;
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Durable, || {
                if !claim_is_current(&connection, sql_id, &claim)? {
                    return Ok(false);
                }
                require_layer(&connection, sql_id)?;
                {
                    let mut statement = driver::prepare(&connection, RECORD_UPSERT)?;
                    for (index, entry) in entries.iter().enumerate() {
                        require_changed(
                            driver::execute_prepared(
                                &mut statement,
                                vec![
                                    text(&entry.key.typename),
                                    text(&entry.key.id),
                                    Value::from_blob(entry.value.clone()),
                                ],
                            )?,
                            1,
                        )?;
                        self.fault_after(TestFaultSite::Complete, index)?;
                    }
                }
                write_derived_rows(&connection, &entries)?;
                write_projection_mutations(&connection, projections)?;
                require_changed(
                    driver::execute(
                        &connection,
                        "DELETE FROM mutation_queue WHERE id = ?1",
                        vec![Value::from_i64(sql_id)],
                    )?,
                    1,
                )?;
                mutation_retry::remove(&connection, sql_id)?;
                Ok(true)
            })
        })();
        self.latch_result(result)
    }

    async fn complete_mutation_with_shadow(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
        reconciliation: OptimisticShadowReconciliation,
        channel: &ChannelWrite,
    ) -> Result<bool, Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            validate_shadow_reconciliation(id, &reconciliation)?;
            let sql_id = mutation_id_to_sql(id)?;
            generation_to_sql(claim.generation)?;
            let entries = prepare_records(entries)?;
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Durable, || {
                if !claim_is_current(&connection, sql_id, &claim)?
                    || !queue_identity_matches(&connection, &reconciliation.expected_queue)?
                {
                    return Ok(false);
                }
                require_layer(&connection, sql_id)?;
                channel_timeline::apply(&connection, channel)?;
                {
                    let mut statement = driver::prepare(&connection, RECORD_UPSERT)?;
                    for (index, entry) in entries.iter().enumerate() {
                        require_changed(
                            driver::execute_prepared(
                                &mut statement,
                                vec![
                                    text(&entry.key.typename),
                                    text(&entry.key.id),
                                    Value::from_blob(entry.value.clone()),
                                ],
                            )?,
                            1,
                        )?;
                        self.fault_after(TestFaultSite::Complete, index)?;
                    }
                }
                write_derived_rows(&connection, &entries)?;
                write_projection_mutations(&connection, projections)?;
                require_changed(
                    driver::execute(
                        &connection,
                        "DELETE FROM mutation_queue WHERE id = ?1",
                        vec![Value::from_i64(sql_id)],
                    )?,
                    1,
                )?;
                mutation_retry::remove(&connection, sql_id)?;
                write_shadow_reconciliation(&connection, reconciliation, |index| {
                    self.fault_after(TestFaultSite::Complete, entries.len() + 1 + index)
                })?;
                self.fault_after(TestFaultSite::Complete, entries.len())?;
                Ok(true)
            })
        })();
        self.latch_result(result)
    }

    async fn discard_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
    ) -> Result<bool, Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            let sql_id = mutation_id_to_sql(id)?;
            generation_to_sql(claim.generation)?;
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Durable, || {
                if !claim_is_current(&connection, sql_id, &claim)? {
                    return Ok(false);
                }
                require_layer(&connection, sql_id)?;
                require_changed(
                    driver::execute(
                        &connection,
                        "DELETE FROM mutation_queue WHERE id = ?1",
                        vec![Value::from_i64(sql_id)],
                    )?,
                    1,
                )?;
                mutation_retry::remove(&connection, sql_id)?;
                self.fault_after(TestFaultSite::Discard, 0)?;
                Ok(true)
            })
        })();
        self.latch_result(result)
    }

    async fn discard_mutation_with_shadow(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        reconciliation: OptimisticShadowReconciliation,
    ) -> Result<bool, Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            validate_shadow_reconciliation(id, &reconciliation)?;
            let sql_id = mutation_id_to_sql(id)?;
            generation_to_sql(claim.generation)?;
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Durable, || {
                if !claim_is_current(&connection, sql_id, &claim)?
                    || !queue_identity_matches(&connection, &reconciliation.expected_queue)?
                {
                    return Ok(false);
                }
                require_layer(&connection, sql_id)?;
                require_changed(
                    driver::execute(
                        &connection,
                        "DELETE FROM mutation_queue WHERE id = ?1",
                        vec![Value::from_i64(sql_id)],
                    )?,
                    1,
                )?;
                mutation_retry::remove(&connection, sql_id)?;
                write_shadow_reconciliation(&connection, reconciliation, |index| {
                    self.fault_after(TestFaultSite::Discard, index + 1)
                })?;
                self.fault_after(TestFaultSite::Discard, 0)?;
                Ok(true)
            })
        })();
        self.latch_result(result)
    }

    async fn clear(&mut self) -> Result<(), Self::Error> {
        self.reset_with_records(Vec::new(), Vec::new()).await
    }

    async fn reset_with_records(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            let entries = prepare_records(entries)?;
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Durable, || {
                driver::execute(&connection, "DELETE FROM optimistic_layers", Vec::new())?;
                self.fault_after(TestFaultSite::Clear, 0)?;
                driver::execute(&connection, "DELETE FROM mutation_queue", Vec::new())?;
                mutation_retry::clear(&connection)?;
                self.fault_after(TestFaultSite::Clear, 1)?;
                driver::execute(&connection, "DELETE FROM search_documents", Vec::new())?;
                driver::execute(&connection, "DELETE FROM index_documents", Vec::new())?;
                driver::execute(&connection, "DELETE FROM records", Vec::new())?;
                calendar::clear(&connection)?;
                sync::clear(&connection)?;
                channel_timeline::clear(&connection)?;
                self.fault_after(TestFaultSite::Clear, 2)?;
                let mut statement = driver::prepare(&connection, RECORD_UPSERT)?;
                for (index, entry) in entries.iter().enumerate() {
                    require_changed(
                        driver::execute_prepared(
                            &mut statement,
                            vec![
                                text(&entry.key.typename),
                                text(&entry.key.id),
                                Value::from_blob(entry.value.clone()),
                            ],
                        )?,
                        1,
                    )?;
                    self.fault_after(TestFaultSite::Put, index)?;
                }
                write_derived_rows(&connection, &entries)?;
                write_projection_mutations(&connection, projections)
            })
        })();
        self.latch_result(result)
    }
}

impl PredicateIndexStorage for TursoStorage {
    fn backfilling(&self, attribute: &Token) -> bool {
        attribute.as_str() == item_filter_index::mail::ATTACHMENT_ATTRIBUTE
            && self.attachment_facts_pending()
    }

    fn finish_backfill(&self, attribute: &Token) -> Result<u64, Self::Error> {
        let mut batches = 0;
        while self.backfilling(attribute) {
            self.write_attachment_facts()?;
            batches += 1;
        }
        Ok(batches)
    }

    fn doubted_shadows(&self, attribute: &Token) -> Result<Vec<PredicateRecordKey>, Self::Error> {
        if attribute.as_str() != item_filter_index::mail::ATTACHMENT_ATTRIBUTE {
            return Ok(Vec::new());
        }
        let mut position = self
            .attachment_facts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *position != Some(mail_attachments::Position::Doubted) {
            return Ok(Vec::new());
        }
        self.require_healthy()?;
        let doubted = self.latch_result(mail_attachments::doubted(&self.connection))?;
        // Only the last batch marks shadows, so once none is left none will
        // be; the next open records it.
        if doubted.is_empty() {
            *position = None;
        }
        Ok(doubted)
    }

    async fn reconcile_predicate_index(
        &self,
        query: &ValidatedIndexQuery,
        baseline: &[PredicateBaselineEntry],
    ) -> Result<PredicateReconciliation, Self::Error> {
        self.require_healthy()?;
        let connection = self.connection();
        let result = driver::read_transaction(&connection, || {
            let optimistic = optimistic_query_status(&connection, query)?;
            // Incomplete authority and unknown shadows are not candidates, but
            // they must not prevent unrelated known-good rows from updating.
            let candidates =
                bounded_selection::select(&connection, query, &optimistic.uncertain_ids, true)?
                    .into_iter()
                    .map(|row| {
                        if row.len() != 2 {
                            return Err(invariant());
                        }
                        Ok(predicate_index::ReferenceHit {
                            record_key: PredicateRecordKey::new(required_text(&row, 0)?)
                                .map_err(|_| invariant())?,
                            sort_value: required_i64(&row, 1)?,
                        })
                    })
                    .collect::<Result<Vec<_>, TursoStorageError>>()?;
            let keys: Vec<_> = baseline
                .iter()
                .map(|entry| entry.record_key.clone())
                .collect();
            let authority = load_projection_states(&connection, &keys)?;
            let shadows = load_optimistic_projections(&connection, &keys)?;
            let present = present_predicate_records(&connection, &keys)?;
            let membership =
                keys.iter()
                    .zip(&authority)
                    .zip(&shadows)
                    .map(|((key, authority), shadow)| {
                        predicate_membership(
                            query,
                            authority.as_ref(),
                            shadow.as_ref(),
                            present.contains(key),
                        )
                    });
            Ok(reconcile_predicate_baseline(
                query,
                baseline,
                membership,
                candidates,
                optimistic.has_shadow,
            ))
        });
        self.latch_result(result)
    }

    async fn delete_batch_with_projections(
        &mut self,
        keys: &[EntityKey<'static>],
        projection_keys: &[PredicateRecordKey],
    ) -> Result<(), Self::Error> {
        self.delete_batch_with_projection_changes(
            keys,
            projection_keys
                .iter()
                .cloned()
                .map(ProjectionMutation::Delete)
                .collect(),
        )
        .await
    }

    async fn delete_batch_with_projection_changes(
        &mut self,
        keys: &[EntityKey<'static>],
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            let keys = keys
                .iter()
                .map(RecordKey::from_entity)
                .collect::<Result<Vec<_>, _>>()?;
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Cache, || {
                let mut record_statement = driver::prepare(&connection, RECORD_DELETE)?;
                let mut search_rowid_statement = driver::prepare(&connection, SEARCH_ROWID)?;
                let mut search_delete_statement = driver::prepare(&connection, SEARCH_DELETE)?;
                for key in &keys {
                    let changed = driver::execute_prepared(
                        &mut record_statement,
                        vec![text(&key.typename), text(&key.id)],
                    )?;
                    if !(0..=1).contains(&changed) {
                        return Err(invariant());
                    }
                    delete_search_document(
                        &mut search_rowid_statement,
                        &mut search_delete_statement,
                        SearchProfile::QuickAccessV1,
                        key,
                    )?;
                }
                calendar::delete_ranges(&connection, &keys)?;
                sync::delete_members(&connection, &keys)?;
                channel_timeline::delete_rows(&connection, &keys)?;
                people_sql::delete(&connection, &keys)?;
                write_projection_mutations(&connection, projections)
            })
        })();
        self.latch_result(result)
    }

    async fn query_predicate_index(
        &self,
        query: &ValidatedIndexQuery,
    ) -> Result<PredicateQueryResult, Self::Error> {
        self.require_healthy()?;
        let connection = self.connection();
        let result = driver::read_transaction(&connection, || {
            if predicate_scope_is_incomplete(&connection, query)? {
                return Ok(PredicateQueryResult::Incomplete);
            }
            let optimistic = optimistic_query_status(&connection, query)?;
            if optimistic.incomplete {
                return Ok(PredicateQueryResult::Incomplete);
            }
            let rows = bounded_selection::select(&connection, query, &[], false)?;
            let mut keys = Vec::with_capacity(rows.len());
            for row in rows {
                if row.len() != 1 {
                    return Err(invariant());
                }
                keys.push(
                    PredicateRecordKey::new(required_text(&row, 0)?).map_err(|_| invariant())?,
                );
            }
            Ok(if optimistic.has_shadow {
                PredicateQueryResult::Optimistic(keys)
            } else {
                PredicateQueryResult::Complete(keys)
            })
        });
        self.latch_result(result)
    }
}

fn validate_shadow_reconciliation(
    id: MutationId,
    reconciliation: &OptimisticShadowReconciliation,
) -> Result<(), TursoStorageError> {
    reconciliation
        .validate(id)
        .map_err(|_| TursoStorageError::InvalidInput)
}

fn queue_snapshot_matches(
    connection: &Db,
    expected: &[MutationQueueSnapshot],
) -> Result<bool, TursoStorageError> {
    let rows = driver::query(
        connection,
        "SELECT id, uuid, superseded, lease_owner, lease_generation, lease_expires_at_ms, next_attempt_at_ms FROM mutation_queue ORDER BY id ASC",
        Vec::new(),
    )?;
    if rows.len() != expected.len() {
        return Ok(false);
    }
    for (row, expected) in rows.iter().zip(expected) {
        if row.len() != 7
            || mutation_id_from_row(required_i64(row, 0)?)? != expected.id
            || parse_uuid(&required_text(row, 1)?)? != expected.uuid
            || parse_boolean(row, 2)? != expected.superseded
            || nullable_text(row, 3)? != expected.lease_owner
            || u64::try_from(required_i64(row, 4)?).map_err(|_| invariant())?
                != expected.lease_generation
            || nullable_i64(row, 5)? != expected.lease_expires_at_ms
            || nullable_i64(row, 6)? != expected.next_attempt_at_ms
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn queue_identity_matches(
    connection: &Db,
    expected: &[MutationId],
) -> Result<bool, TursoStorageError> {
    let rows = driver::query(
        connection,
        "SELECT id FROM mutation_queue ORDER BY id ASC",
        Vec::new(),
    )?;
    if rows.len() != expected.len() {
        return Ok(false);
    }
    for (row, expected) in rows.iter().zip(expected) {
        if row.len() != 1 || mutation_id_from_row(required_i64(row, 0)?)? != *expected {
            return Ok(false);
        }
    }
    Ok(true)
}

fn write_shadow_reconciliation(
    connection: &Db,
    reconciliation: OptimisticShadowReconciliation,
    mut after_write: impl FnMut(usize) -> Result<(), TursoStorageError>,
) -> Result<(), TursoStorageError> {
    for key in &reconciliation.affected_keys {
        delete_optimistic_projection(connection, key)?;
    }
    for (index, replacement) in reconciliation.replacements.into_iter().enumerate() {
        insert_optimistic_projection(
            connection,
            mutation_id_to_sql(replacement.owner)?,
            replacement.state,
            replacement.uncertainty,
        )?;
        after_write(index)?;
    }
    Ok(())
}

/// Leases the queue head when it is runnable and not leased, inside the
/// caller's transaction.
fn claim_head(
    connection: &Db,
    request: &MutationClaimRequest,
) -> Result<Option<ClaimedMutation>, TursoStorageError> {
    let rows = driver::query(connection, QUEUE_HEAD_SELECT, Vec::new())?;
    let Some(row) = rows.first() else {
        if !driver::query(connection, ANY_LAYER_SELECT, Vec::new())?.is_empty() {
            return Err(invariant());
        }
        return Ok(None);
    };
    if rows.len() != 1 {
        return Err(invariant());
    }
    let mut parsed = parse_queue_row(row)?;
    let optimistic = parsed.optimistic.take().ok_or_else(invariant)?;
    if parsed
        .mutation
        .next_attempt_at_ms
        .is_some_and(|next| next > request.now_ms)
        || parsed
            .mutation
            .lease_expires_at_ms
            .is_some_and(|expiry| expiry > request.now_ms)
    {
        return Ok(None);
    }

    parsed.mutation.attempt_count = parsed.mutation.attempt_count.saturating_add(1);
    parsed.mutation.lease_generation = parsed.mutation.lease_generation.saturating_add(1);
    let generation =
        generation_to_sql(parsed.mutation.lease_generation).map_err(|_| invariant())?;
    parsed.mutation.next_attempt_at_ms = None;
    parsed.mutation.lease_owner = Some(request.owner.clone());
    parsed.mutation.lease_expires_at_ms = Some(request.lease_expires_at_ms);
    require_changed(
        driver::execute(
            connection,
            "UPDATE mutation_queue SET attempt_count = ?2, next_attempt_at_ms = NULL, lease_owner = ?3, lease_generation = ?4, lease_expires_at_ms = ?5 WHERE id = ?1",
            vec![
                Value::from_i64(mutation_id_to_sql(parsed.id)?),
                Value::from_i64(i64::from(parsed.mutation.attempt_count)),
                text(&request.owner),
                Value::from_i64(generation),
                Value::from_i64(request.lease_expires_at_ms),
            ],
        )?,
        1,
    )?;
    Ok(Some(ClaimedMutation {
        queued: QueuedMutation {
            id: parsed.id,
            uuid: parsed.uuid,
            superseded: parsed.superseded,
            mutation: parsed.mutation,
            optimistic,
        },
        lease_generation: u64::try_from(generation).map_err(|_| invariant())?,
    }))
}

fn write_upsert_shadow_reconciliation(
    connection: &Db,
    enqueued: MutationId,
    reconciliation: OptimisticUpsertReconciliation,
    mut after_write: impl FnMut(usize) -> Result<(), TursoStorageError>,
) -> Result<(), TursoStorageError> {
    for key in &reconciliation.affected_keys {
        delete_optimistic_projection(connection, key)?;
    }
    for (index, replacement) in reconciliation.replacements.into_iter().enumerate() {
        let owner = match replacement.owner {
            StagedOptimisticProjectionOwner::Existing(owner) => owner,
            StagedOptimisticProjectionOwner::Enqueued => enqueued,
        };
        insert_optimistic_projection(
            connection,
            mutation_id_to_sql(owner)?,
            replacement.state,
            replacement.uncertainty,
        )?;
        after_write(index)?;
    }
    Ok(())
}

fn delete_optimistic_projection(
    connection: &Db,
    record_key: &PredicateRecordKey,
) -> Result<(), TursoStorageError> {
    let changed = driver::execute(
        connection,
        OPTIMISTIC_INDEX_DOCUMENT_DELETE,
        vec![text(record_key.as_str())],
    )?;
    if (0..=1).contains(&changed) {
        Ok(())
    } else {
        Err(invariant())
    }
}

fn insert_optimistic_projection(
    connection: &Db,
    owner: i64,
    state: OptimisticProjectionState,
    uncertainty: OptimisticUncertainty,
) -> Result<(), TursoStorageError> {
    let (state_code, incomplete_kind_code) = optimistic_projection_state_code(&state);
    let rows = driver::query(
        connection,
        OPTIMISTIC_INDEX_DOCUMENT_INSERT,
        vec![
            Value::from_i64(owner),
            text(state.record_key().as_str()),
            text(state.profile().token().as_str()),
            text(state.partition().as_str()),
            Value::from_i64(state_code),
            optional_i64(incomplete_kind_code),
        ],
    )?;
    let document_id = match rows.as_slice() {
        [row] if row.len() == 1 => required_i64(row, 0)?,
        _ => return Err(invariant()),
    };
    if let OptimisticProjectionState::Complete(document) = state {
        for fact in document.exact_facts {
            require_changed(
                driver::execute(
                    connection,
                    OPTIMISTIC_EXACT_FACT_INSERT,
                    vec![
                        Value::from_i64(document_id),
                        text(fact.attribute.as_str()),
                        Value::from_blob(fact.value.as_bytes().to_vec()),
                    ],
                )?,
                1,
            )?;
        }
        for fact in document.integer_facts {
            require_changed(
                driver::execute(
                    connection,
                    OPTIMISTIC_INTEGER_FACT_INSERT,
                    vec![
                        Value::from_i64(document_id),
                        text(fact.attribute.as_str()),
                        Value::from_i64(fact.value),
                    ],
                )?,
                1,
            )?;
        }
        for fact in document.sort_facts {
            require_changed(
                driver::execute(
                    connection,
                    OPTIMISTIC_SORT_FACT_INSERT,
                    vec![
                        Value::from_i64(document_id),
                        text(fact.attribute.as_str()),
                        Value::from_i64(fact.value),
                    ],
                )?,
                1,
            )?;
        }
    }
    write_optimistic_uncertainty(connection, document_id, uncertainty)
}

fn write_optimistic_uncertainty(
    connection: &Db,
    document_id: i64,
    uncertainty: OptimisticUncertainty,
) -> Result<(), TursoStorageError> {
    let attributes = match uncertainty {
        OptimisticUncertainty::Attributes(attributes) => attributes
            .into_iter()
            .map(|attribute| attribute.as_str().to_owned())
            .collect::<Vec<_>>(),
        OptimisticUncertainty::AllExcept(certain) => {
            std::iter::once(UNCERTAINTY_ALL_V1.to_owned())
                .chain(certain.into_iter().map(|attribute| {
                    format!("{UNCERTAINTY_CERTAIN_V1_PREFIX}{}", attribute.as_str())
                }))
                .collect()
        }
    };
    for attribute in attributes {
        require_changed(
            driver::execute(
                connection,
                OPTIMISTIC_UNCERTAINTY_INSERT,
                vec![Value::from_i64(document_id), text(&attribute)],
            )?,
            1,
        )?;
    }
    Ok(())
}

fn optimistic_projection_state_code(state: &OptimisticProjectionState) -> (i64, Option<i64>) {
    match state {
        OptimisticProjectionState::Complete(_) => {
            (OptimisticIndexDocumentState::Complete as i64, None)
        }
        OptimisticProjectionState::Deleted { .. } => {
            (OptimisticIndexDocumentState::Deleted as i64, None)
        }
        OptimisticProjectionState::Incomplete { kind, .. } => (
            OptimisticIndexDocumentState::Incomplete as i64,
            Some(projection_state_code(*kind)),
        ),
    }
}

fn write_projection_mutations(
    connection: &Db,
    mutations: Vec<ProjectionMutation>,
) -> Result<(), TursoStorageError> {
    // Contact facts are cache-owned derivatives of normalized authority. A
    // caller's generic projection cannot add membership, replace private names,
    // or erase facts without removing the underlying contact record.
    let mutations = mutations
        .into_iter()
        .filter(|mutation| {
            !mutation
                .record_key()
                .as_str()
                .starts_with("GraphqlContact:")
        })
        .collect::<Vec<_>>();
    let keys = mutations
        .iter()
        .map(ProjectionMutation::record_key)
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if keys.is_empty() {
        return Ok(());
    }
    let states = if mutations
        .iter()
        .all(|mutation| matches!(mutation, ProjectionMutation::Delete(_)))
    {
        // Retirement deletes whole projection families. Their final state is
        // known without reconstructing every old document and fact first.
        let mut delete = driver::prepare(connection, INDEX_DOCUMENT_DELETE)?;
        for key in &keys {
            let changed = driver::execute_prepared(&mut delete, vec![text(key.as_str())])?;
            if !(0..=1).contains(&changed) {
                return Err(invariant());
            }
        }
        HashMap::new()
    } else {
        let previous = load_projection_states(connection, &keys)?;
        let mut states = keys
            .iter()
            .cloned()
            .zip(previous.iter().cloned())
            .filter_map(|(key, state)| state.map(|state| (key, state)))
            .collect::<HashMap<_, _>>();
        apply_authoritative_projection_mutations(&mut states, &mutations);
        // Unchanged refreshes must not rewrite all facts while holding the lock.
        let mut facts = PendingFacts::default();
        for (key, previous) in keys.iter().zip(previous) {
            let next = states.get(key);
            if next != previous.as_ref() {
                write_stored_projection_state(
                    connection,
                    key,
                    Stored::Loaded(previous.as_ref()),
                    next,
                    &mut facts,
                )?;
            }
        }
        facts.insert(connection)?;
        states
    };
    // Network snapshots and realtime writes must rebase pending member edits
    // in the same transaction, not leave a shadow based on older authority.
    recompose_shadows(
        connection,
        &keys,
        &states,
        &cache_core::identity::IdentityMap::new(),
    )
}

/// Composes the shadow of each of `keys`, which are sorted, again: the queued
/// writes' projection mutations of the key over `states`, the stored
/// projections they rebase onto (a key missing from it has none). A queued
/// projection is moved through `identities` first: the server keys that
/// settled creates gave the local keys a queued write names.
fn recompose_shadows(
    connection: &Db,
    keys: &[PredicateRecordKey],
    states: &HashMap<PredicateRecordKey, ProjectionState>,
    identities: &cache_core::identity::IdentityMap,
) -> Result<(), TursoStorageError> {
    if keys.is_empty() {
        return Ok(());
    }
    let sources = driver::query(connection, QUEUE_SELECT, Vec::new())?
        .into_iter()
        .map(|row| {
            let row = parse_queue_row(&row)?;
            let source = cache_core::queue::decode_optimistic_source(
                &row.optimistic.ok_or_else(invariant)?.optimistic_data_json,
            )
            .map_err(|_| invariant())?;
            Ok((row.id, source))
        })
        .collect::<Result<Vec<_>, TursoStorageError>>()?;
    // With no queued mutation there is no layer to compose and, unless an
    // older file kept one, no shadow to delete.
    if sources.is_empty()
        && driver::query(connection, OPTIMISTIC_INDEX_DOCUMENT_ANY, Vec::new())?.is_empty()
    {
        return Ok(());
    }
    // Index each pending contribution once per batch. A large retirement
    // page must not scan the whole queue again for each deleted key.
    let mut by_key: HashMap<_, BTreeMap<_, Vec<_>>> = HashMap::new();
    for (owner, source) in sources {
        for mut mutation in source.projection_mutations {
            cache_core::identity::remap_projection(&mut mutation, identities);
            if keys.binary_search(mutation.record_key()).is_ok() {
                by_key
                    .entry(mutation.record_key().clone())
                    .or_default()
                    .entry(owner)
                    .or_default()
                    .push(mutation);
            }
        }
    }
    let mut delete = driver::prepare(connection, OPTIMISTIC_INDEX_DOCUMENT_DELETE)?;
    for key in keys {
        let changed = driver::execute_prepared(&mut delete, vec![text(key.as_str())])?;
        if !(0..=1).contains(&changed) {
            return Err(invariant());
        }
        let layers = by_key
            .get(key)
            .into_iter()
            .flat_map(|owners| owners.iter())
            .map(
                |(owner, mutations)| cache_core::predicate::ProjectionMutationLayer {
                    owner: *owner,
                    mutations,
                },
            )
            .collect::<Vec<_>>();
        if let Some(shadow) = cache_core::predicate::compose_effective_optimistic_projection(
            key,
            states.get(key),
            &layers,
        )
        .map_err(|_| invariant())?
        {
            insert_optimistic_projection(
                connection,
                mutation_id_to_sql(shadow.owner)?,
                shadow.state,
                shadow.uncertainty,
            )?;
        }
    }
    Ok(())
}

/// Write `state` over `previous`, the state this transaction loaded for the
/// key (`None` when unknown or absent).
fn write_projection_state(
    connection: &Db,
    record_key: &PredicateRecordKey,
    previous: Option<&ProjectionState>,
    state: Option<&ProjectionState>,
) -> Result<(), TursoStorageError> {
    let mut facts = PendingFacts::default();
    let stored = previous.map_or(Stored::Unknown, |previous| Stored::Loaded(Some(previous)));
    write_stored_projection_state(connection, record_key, stored, state, &mut facts)?;
    facts.insert(connection)
}

/// What a transaction knows of a key's stored projection before writing it.
#[derive(Clone, Copy)]
enum Stored<'a> {
    /// Not loaded: the key may have a row and facts.
    Unknown,
    /// Loaded in this transaction. `None`: the key has no row, so no facts.
    Loaded(Option<&'a ProjectionState>),
}

/// Write `state` over what is stored for the key. The facts of a rewritten
/// document go to `facts`, which the caller inserts before the transaction
/// ends.
fn write_stored_projection_state(
    connection: &Db,
    record_key: &PredicateRecordKey,
    stored: Stored<'_>,
    state: Option<&ProjectionState>,
    facts: &mut PendingFacts,
) -> Result<(), TursoStorageError> {
    let (previous, absent) = match stored {
        Stored::Unknown => (None, false),
        Stored::Loaded(previous) => (previous, previous.is_none()),
    };
    match state {
        Some(ProjectionState::Complete(document)) => {
            document.validate().map_err(|_| invariant())?;
            if let Some(ProjectionState::Complete(old)) = previous
                && old.record_key == document.record_key
                && old.profile == document.profile
                && old.partition == document.partition
                && facts_are_distinct(document)
            {
                return write_fact_delta(connection, record_key, old, document);
            }
            let document_id = upsert_index_document(
                connection,
                &document.record_key,
                &document.profile,
                &document.partition,
                0,
            )?;
            // A key with no row has no facts: deleting them dirtied nothing
            // but cost three statements per document of a cold write.
            if !absent {
                delete_index_facts(connection, document_id)?;
            }
            facts.push(document_id, document);
        }
        Some(ProjectionState::Incomplete {
            profile,
            partition,
            kind,
            ..
        }) => {
            let document_id = upsert_index_document(
                connection,
                record_key,
                profile,
                partition,
                projection_state_code(*kind),
            )?;
            if !absent {
                delete_index_facts(connection, document_id)?;
            }
        }
        None => {
            let changed = driver::execute(
                connection,
                INDEX_DOCUMENT_DELETE,
                vec![text(record_key.as_str())],
            )?;
            if !(0..=1).contains(&changed) {
                return Err(invariant());
            }
        }
    }
    Ok(())
}

/// Fact rows of fully written documents, inserted together once a write has
/// given every document its row: a few multi-row statements in place of one
/// statement per fact.
#[derive(Default)]
struct PendingFacts {
    exact: Vec<Value>,
    integer: Vec<Value>,
    sort: Vec<Value>,
}

impl PendingFacts {
    fn push(&mut self, document_id: i64, document: &predicate_index::IndexDocument) {
        for fact in &document.exact_facts {
            self.exact.extend([
                Value::from_i64(document_id),
                text(fact.attribute.as_str()),
                Value::from_blob(fact.value.as_bytes().to_vec()),
            ]);
        }
        for fact in &document.integer_facts {
            self.integer.extend([
                Value::from_i64(document_id),
                text(fact.attribute.as_str()),
                Value::from_i64(fact.value),
            ]);
        }
        for fact in &document.sort_facts {
            self.sort.extend([
                Value::from_i64(document_id),
                text(fact.attribute.as_str()),
                Value::from_i64(fact.value),
            ]);
        }
    }

    fn insert(self, connection: &Db) -> Result<(), TursoStorageError> {
        for (table, values) in [
            ("exact_facts", self.exact),
            ("integer_facts", self.integer),
            ("sort_facts", self.sort),
        ] {
            insert_rows(
                connection,
                &crate::sql!(
                    "INSERT INTO {table} (document_id, attribute, value) VALUES ",
                    table
                ),
                "",
                3,
                values,
            )?;
        }
        Ok(())
    }
}

/// Rows per multi-row INSERT, largest first. A batch is cut greedily into
/// these sizes, so each table needs at most four statement texts and a batch
/// of n rows at most n / 64 + 9 statements.
const INSERT_BATCH_SIZES: [usize; 4] = [64, 16, 4, 1];

/// The row counts `rows` rows are inserted in, largest first.
pub(super) fn insert_batches(mut rows: usize) -> impl Iterator<Item = usize> {
    INSERT_BATCH_SIZES.into_iter().flat_map(move |size| {
        let count = rows / size;
        rows %= size;
        std::iter::repeat_n(size, count)
    })
}

/// Inserts `values`, `width` per row, with `prefix` + placeholder rows +
/// `suffix` statements, and requires each statement to change every row it
/// inserts.
fn insert_rows(
    connection: &Db,
    prefix: impl SqlPart + Copy,
    suffix: &'static str,
    width: usize,
    values: Vec<Value>,
) -> Result<(), TursoStorageError> {
    if !values.len().is_multiple_of(width) {
        return Err(invariant());
    }
    let row = crate::sql!("({placeholders})", placeholders = Sql::placeholders(width));
    let mut values = values.into_iter();
    for size in insert_batches(values.len() / width) {
        let mut sql = Sql::new();
        sql.push(prefix)
            .push(Sql::repeat(&row, size, ", "))
            .push(suffix);
        let changed = driver::execute(
            connection,
            &sql,
            values.by_ref().take(size * width).collect(),
        )?;
        require_changed(changed, i64::try_from(size).map_err(|_| invariant())?)?;
    }
    Ok(())
}

/// Whether a full write of `document` would insert no fact twice. A document
/// that would is left to the full write, which refuses it.
fn facts_are_distinct(document: &predicate_index::IndexDocument) -> bool {
    let exact = document.exact_facts.iter().collect::<BTreeSet<_>>();
    let integer = document.integer_facts.iter().collect::<BTreeSet<_>>();
    exact.len() == document.exact_facts.len() && integer.len() == document.integer_facts.len()
}

/// Change only the facts that differ between two complete documents of one
/// key. A refresh usually changes a few facts of a document; deleting and
/// reinserting all of them dirtied every index page they live on.
fn write_fact_delta(
    connection: &Db,
    record_key: &PredicateRecordKey,
    old: &predicate_index::IndexDocument,
    next: &predicate_index::IndexDocument,
) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        INDEX_DOCUMENT_ID,
        vec![text(record_key.as_str())],
    )?;
    let document_id = match rows.as_slice() {
        [row] if row.len() == 1 => required_i64(row, 0)?,
        _ => return Err(invariant()),
    };
    let exact = |fact: &predicate_index::ExactFact| {
        vec![
            Value::from_i64(document_id),
            text(fact.attribute.as_str()),
            Value::from_blob(fact.value.as_bytes().to_vec()),
        ]
    };
    let integer = |fact: &predicate_index::IntegerFact| {
        vec![
            Value::from_i64(document_id),
            text(fact.attribute.as_str()),
            Value::from_i64(fact.value),
        ]
    };
    write_changed_facts(
        connection,
        &old.exact_facts,
        &next.exact_facts,
        EXACT_FACT_DELETE,
        EXACT_FACT_INSERT,
        exact,
    )?;
    write_changed_facts(
        connection,
        &old.integer_facts,
        &next.integer_facts,
        INTEGER_FACT_DELETE,
        INTEGER_FACT_INSERT,
        integer,
    )?;
    write_changed_facts(
        connection,
        &old.sort_facts,
        &next.sort_facts,
        SORT_FACT_DELETE,
        SORT_FACT_INSERT,
        integer,
    )
}

/// Delete the facts only `old` has, then insert the ones only `next` has.
/// Deleting first frees a sort attribute whose value changed.
fn write_changed_facts<F: Ord>(
    connection: &Db,
    old: &[F],
    next: &[F],
    delete: &'static str,
    insert: &'static str,
    parameters: impl Fn(&F) -> Vec<Value>,
) -> Result<(), TursoStorageError> {
    let old_set = old.iter().collect::<BTreeSet<_>>();
    let next_set = next.iter().collect::<BTreeSet<_>>();
    for fact in old_set.difference(&next_set) {
        require_changed(driver::execute(connection, delete, parameters(fact))?, 1)?;
    }
    for fact in next.iter().filter(|fact| !old_set.contains(fact)) {
        require_changed(driver::execute(connection, insert, parameters(fact))?, 1)?;
    }
    Ok(())
}

fn upsert_index_document(
    connection: &Db,
    record_key: &PredicateRecordKey,
    profile: &Profile,
    partition: &Token,
    state: i64,
) -> Result<i64, TursoStorageError> {
    let rows = driver::query(
        connection,
        INDEX_DOCUMENT_UPSERT,
        vec![
            text(record_key.as_str()),
            text(profile.token().as_str()),
            text(partition.as_str()),
            Value::from_i64(state),
        ],
    )?;
    match rows.as_slice() {
        [row] if row.len() == 1 => required_i64(row, 0),
        _ => Err(invariant()),
    }
}

fn delete_index_facts(connection: &Db, document_id: i64) -> Result<(), TursoStorageError> {
    for sql in INDEX_FACTS_DELETE {
        let changed = driver::execute(connection, sql, vec![Value::from_i64(document_id)])?;
        if changed < 0 {
            return Err(invariant());
        }
    }
    Ok(())
}

fn projection_state_code(kind: ProjectionIncompleteKind) -> i64 {
    match kind {
        ProjectionIncompleteKind::Dirty => 1,
        ProjectionIncompleteKind::Missing => 2,
        ProjectionIncompleteKind::IncompatibleVersion => 3,
    }
}

fn load_projection_states(
    connection: &Db,
    keys: &[PredicateRecordKey],
) -> Result<Vec<Option<ProjectionState>>, TursoStorageError> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    // One read of every requested document, complete or not; facts are then
    // loaded for the complete ones only.
    let placeholders = sql_placeholders(keys.len());
    let rows = driver::query(
        connection,
        &crate::sql!(
            "SELECT id, record_key, profile, partition, state FROM index_documents WHERE record_key IN ({placeholders})",
            placeholders
        ),
        keys.iter().map(|key| text(key.as_str())).collect(),
    )?;
    let mut by_id = HashMap::with_capacity(rows.len());
    let mut documents = HashMap::with_capacity(rows.len());
    let mut incomplete = HashMap::new();
    for row in rows {
        if row.len() != 5 {
            return Err(invariant());
        }
        let id = required_i64(&row, 0)?;
        let record_key =
            PredicateRecordKey::new(required_text(&row, 1)?).map_err(|_| invariant())?;
        let profile = Profile::new(Token::new(required_text(&row, 2)?).map_err(|_| invariant())?);
        let partition = Token::new(required_text(&row, 3)?).map_err(|_| invariant())?;
        let state = required_i64(&row, 4)?;
        if state != 0 {
            incomplete.insert(
                record_key.clone(),
                ProjectionState::Incomplete {
                    record_key,
                    profile,
                    partition,
                    kind: projection_incomplete_kind(state)?,
                },
            );
            continue;
        }
        by_id.insert(id, record_key.clone());
        documents.insert(
            record_key.clone(),
            predicate_index::IndexDocument {
                record_key,
                profile,
                partition,
                exact_facts: Vec::new(),
                integer_facts: Vec::new(),
                sort_facts: Vec::new(),
            },
        );
    }
    load_index_facts(connection, &by_id, &mut documents)?;
    Ok(keys
        .iter()
        .map(|key| match incomplete.get(key) {
            Some(state) => Some(state.clone()),
            None => documents.get(key).cloned().map(ProjectionState::Complete),
        })
        .collect())
}

fn projection_incomplete_kind(state: i64) -> Result<ProjectionIncompleteKind, TursoStorageError> {
    match state {
        1 => Ok(ProjectionIncompleteKind::Dirty),
        2 => Ok(ProjectionIncompleteKind::Missing),
        3 => Ok(ProjectionIncompleteKind::IncompatibleVersion),
        _ => Err(invariant()),
    }
}

fn load_optimistic_projections(
    connection: &Db,
    keys: &[PredicateRecordKey],
) -> Result<Vec<Option<EffectiveOptimisticProjection>>, TursoStorageError> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = sql_placeholders(keys.len());
    let rows = driver::query(
        connection,
        &crate::sql!(
            "SELECT id, owner_mutation_id, record_key, profile, partition, state, incomplete_kind FROM optimistic_index_documents WHERE record_key IN ({placeholders})",
            placeholders
        ),
        keys.iter().map(|key| text(key.as_str())).collect(),
    )?;
    let mut by_id = HashMap::with_capacity(rows.len());
    let mut projections = HashMap::with_capacity(rows.len());
    for row in rows {
        if row.len() != 7 {
            return Err(invariant());
        }
        let id = required_i64(&row, 0)?;
        let owner = u64::try_from(required_i64(&row, 1)?).map_err(|_| invariant())?;
        let record_key =
            PredicateRecordKey::new(required_text(&row, 2)?).map_err(|_| invariant())?;
        let profile = Profile::new(Token::new(required_text(&row, 3)?).map_err(|_| invariant())?);
        let partition = Token::new(required_text(&row, 4)?).map_err(|_| invariant())?;
        let incomplete_kind = nullable_i64(&row, 6)?;
        let state = match OptimisticIndexDocumentState::try_from(required_i64(&row, 5)?)? {
            OptimisticIndexDocumentState::Complete => {
                if incomplete_kind.is_some() {
                    return Err(invariant());
                }
                OptimisticProjectionState::Complete(predicate_index::IndexDocument {
                    record_key: record_key.clone(),
                    profile,
                    partition,
                    exact_facts: Vec::new(),
                    integer_facts: Vec::new(),
                    sort_facts: Vec::new(),
                })
            }
            OptimisticIndexDocumentState::Deleted => {
                if incomplete_kind.is_some() {
                    return Err(invariant());
                }
                OptimisticProjectionState::Deleted {
                    record_key: record_key.clone(),
                    profile,
                    partition,
                }
            }
            OptimisticIndexDocumentState::Incomplete => OptimisticProjectionState::Incomplete {
                record_key: record_key.clone(),
                profile,
                partition,
                kind: projection_incomplete_kind(incomplete_kind.ok_or_else(invariant)?)?,
            },
        };
        if by_id.insert(id, record_key.clone()).is_some()
            || projections
                .insert(
                    record_key,
                    EffectiveOptimisticProjection {
                        owner,
                        state,
                        uncertainty: OptimisticUncertainty::default(),
                    },
                )
                .is_some()
        {
            return Err(invariant());
        }
    }
    if by_id.is_empty() {
        return Ok(vec![None; keys.len()]);
    }

    let id_placeholders = sql_placeholders(by_id.len());
    let ids = by_id.keys().copied().collect::<Vec<_>>();
    let id_parameters = || ids.iter().copied().map(Value::from_i64).collect::<Vec<_>>();
    for row in driver::query(
        connection,
        &crate::sql!(
            "SELECT document_id, attribute, value FROM optimistic_exact_facts WHERE document_id IN ({id_placeholders})",
            id_placeholders
        ),
        id_parameters(),
    )? {
        let projection = optimistic_projection_by_document_id(&mut projections, &by_id, &row)?;
        let OptimisticProjectionState::Complete(document) = &mut projection.state else {
            return Err(invariant());
        };
        document.exact_facts.push(predicate_index::ExactFact {
            attribute: Token::new(required_text(&row, 1)?).map_err(|_| invariant())?,
            value: predicate_index::ExactValue::new(required_blob(&row, 2)?)
                .map_err(|_| invariant())?,
        });
    }
    for row in driver::query(
        connection,
        &crate::sql!(
            "SELECT document_id, attribute, value FROM optimistic_integer_facts WHERE document_id IN ({id_placeholders})",
            id_placeholders
        ),
        id_parameters(),
    )? {
        let projection = optimistic_projection_by_document_id(&mut projections, &by_id, &row)?;
        let OptimisticProjectionState::Complete(document) = &mut projection.state else {
            return Err(invariant());
        };
        document.integer_facts.push(predicate_index::IntegerFact {
            attribute: Token::new(required_text(&row, 1)?).map_err(|_| invariant())?,
            value: required_i64(&row, 2)?,
        });
    }
    for row in driver::query(
        connection,
        &crate::sql!(
            "SELECT document_id, attribute, value FROM optimistic_sort_facts WHERE document_id IN ({id_placeholders})",
            id_placeholders
        ),
        id_parameters(),
    )? {
        let projection = optimistic_projection_by_document_id(&mut projections, &by_id, &row)?;
        let OptimisticProjectionState::Complete(document) = &mut projection.state else {
            return Err(invariant());
        };
        document.sort_facts.push(predicate_index::IntegerFact {
            attribute: Token::new(required_text(&row, 1)?).map_err(|_| invariant())?,
            value: required_i64(&row, 2)?,
        });
    }
    let mut raw_uncertainty: HashMap<i64, Vec<String>> = HashMap::new();
    for row in driver::query(
        connection,
        &crate::sql!(
            "SELECT document_id, attribute FROM optimistic_uncertain_attributes WHERE document_id IN ({id_placeholders})",
            id_placeholders
        ),
        id_parameters(),
    )? {
        raw_uncertainty
            .entry(required_i64(&row, 0)?)
            .or_default()
            .push(required_text(&row, 1)?);
    }
    for (id, attributes) in raw_uncertainty {
        let key = by_id.get(&id).ok_or_else(invariant)?;
        projections.get_mut(key).ok_or_else(invariant)?.uncertainty =
            parse_optimistic_uncertainty(attributes)?;
    }
    for projection in projections.values_mut() {
        if let OptimisticProjectionState::Complete(document) = &mut projection.state {
            document.canonicalize();
        }
        projection.validate().map_err(|_| invariant())?;
    }
    Ok(keys
        .iter()
        .map(|key| projections.get(key).cloned())
        .collect())
}

fn optimistic_projection_by_document_id<'a>(
    projections: &'a mut HashMap<PredicateRecordKey, EffectiveOptimisticProjection>,
    by_id: &HashMap<i64, PredicateRecordKey>,
    row: &[Value],
) -> Result<&'a mut EffectiveOptimisticProjection, TursoStorageError> {
    let record_key = by_id.get(&required_i64(row, 0)?).ok_or_else(invariant)?;
    projections.get_mut(record_key).ok_or_else(invariant)
}

fn parse_optimistic_uncertainty(
    attributes: Vec<String>,
) -> Result<OptimisticUncertainty, TursoStorageError> {
    let wildcard = attributes
        .iter()
        .any(|attribute| attribute == UNCERTAINTY_ALL_V1);
    let mut regular = BTreeSet::new();
    let mut certain = BTreeSet::new();
    for attribute in attributes {
        if attribute == UNCERTAINTY_ALL_V1 {
            continue;
        }
        if let Some(attribute) = attribute.strip_prefix(UNCERTAINTY_CERTAIN_V1_PREFIX) {
            if !wildcard {
                return Err(invariant());
            }
            certain.insert(Token::new(attribute).map_err(|_| invariant())?);
        } else {
            if wildcard {
                return Err(invariant());
            }
            regular.insert(Token::new(attribute).map_err(|_| invariant())?);
        }
    }
    Ok(if wildcard {
        OptimisticUncertainty::AllExcept(certain)
    } else {
        OptimisticUncertainty::Attributes(regular)
    })
}

fn sql_placeholders(count: usize) -> Sql {
    Sql::numbered_placeholders(1, count)
}

/// Fills the facts of complete index documents, keyed by their row ids.
fn load_index_facts(
    connection: &Db,
    by_id: &HashMap<i64, PredicateRecordKey>,
    documents: &mut HashMap<PredicateRecordKey, predicate_index::IndexDocument>,
) -> Result<(), TursoStorageError> {
    if by_id.is_empty() {
        return Ok(());
    }
    let id_placeholders = sql_placeholders(by_id.len());
    let ids = by_id.keys().copied().collect::<Vec<_>>();
    let id_parameters = || ids.iter().copied().map(Value::from_i64).collect::<Vec<_>>();
    for row in driver::query(
        connection,
        &crate::sql!(
            "SELECT document_id, attribute, value FROM exact_facts WHERE document_id IN ({id_placeholders})",
            id_placeholders
        ),
        id_parameters(),
    )? {
        let record_key = by_id.get(&required_i64(&row, 0)?).ok_or_else(invariant)?;
        documents
            .get_mut(record_key)
            .ok_or_else(invariant)?
            .exact_facts
            .push(predicate_index::ExactFact {
                attribute: Token::new(required_text(&row, 1)?).map_err(|_| invariant())?,
                value: predicate_index::ExactValue::new(required_blob(&row, 2)?)
                    .map_err(|_| invariant())?,
            });
    }
    for row in driver::query(
        connection,
        &crate::sql!(
            "SELECT document_id, attribute, value FROM integer_facts WHERE document_id IN ({id_placeholders})",
            id_placeholders
        ),
        id_parameters(),
    )? {
        let record_key = by_id.get(&required_i64(&row, 0)?).ok_or_else(invariant)?;
        documents
            .get_mut(record_key)
            .ok_or_else(invariant)?
            .integer_facts
            .push(predicate_index::IntegerFact {
                attribute: Token::new(required_text(&row, 1)?).map_err(|_| invariant())?,
                value: required_i64(&row, 2)?,
            });
    }
    for row in driver::query(
        connection,
        &crate::sql!(
            "SELECT document_id, attribute, value FROM sort_facts WHERE document_id IN ({id_placeholders})",
            id_placeholders
        ),
        id_parameters(),
    )? {
        let record_key = by_id.get(&required_i64(&row, 0)?).ok_or_else(invariant)?;
        documents
            .get_mut(record_key)
            .ok_or_else(invariant)?
            .sort_facts
            .push(predicate_index::IntegerFact {
                attribute: Token::new(required_text(&row, 1)?).map_err(|_| invariant())?,
                value: required_i64(&row, 2)?,
            });
    }

    for document in documents.values_mut() {
        document.canonicalize();
        document.validate().map_err(|_| invariant())?;
    }
    Ok(())
}

fn present_predicate_records(
    connection: &Db,
    keys: &[PredicateRecordKey],
) -> Result<BTreeSet<PredicateRecordKey>, TursoStorageError> {
    let mut present = BTreeSet::new();
    // Point lookups through records' composite primary key; never scan/decode
    // normalized blobs just to distinguish an unknown baseline from a deletion.
    for batch in keys.chunks(500) {
        let mut parameters = Vec::with_capacity(batch.len() * 2);
        for key in batch {
            let parsed = RecordKey::from_entity(&EntityKey(key.as_str().into()))?;
            parameters.extend([text(&parsed.typename), text(&parsed.id)]);
        }
        let values = Sql::repeat("(?, ?)", batch.len(), ", ");
        let sql = crate::sql!(
            "WITH requested(typename, id) AS (VALUES {values}) SELECT r.__typename, r.id FROM requested AS q JOIN records AS r ON r.__typename = q.typename AND r.id = q.id",
            values
        );
        for row in driver::query(connection, &sql, parameters)? {
            if row.len() != 2 {
                return Err(invariant());
            }
            present.insert(
                PredicateRecordKey::new(format!(
                    "{}:{}",
                    required_text(&row, 0)?,
                    required_text(&row, 1)?
                ))
                .map_err(|_| invariant())?,
            );
        }
    }
    Ok(present)
}

fn predicate_scope_is_incomplete(
    connection: &Db,
    query: &ValidatedIndexQuery,
) -> Result<bool, TursoStorageError> {
    let descriptor = query.as_query();
    for partition in &descriptor.partitions {
        let parameters = vec![
            text(descriptor.profile.token().as_str()),
            text(partition.partition.as_str()),
        ];
        if !driver::query(connection, INCOMPLETE_SCOPE_DOCUMENT, parameters)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Clone, Debug, Default)]
struct OptimisticQueryStatus {
    has_shadow: bool,
    incomplete: bool,
    uncertain_ids: Vec<i64>,
}

fn optimistic_query_status(
    connection: &Db,
    query: &ValidatedIndexQuery,
) -> Result<OptimisticQueryStatus, TursoStorageError> {
    let descriptor = query.as_query();
    let current_clauses = Sql::repeat(
        "(d.profile = ? AND d.partition = ?)",
        descriptor.partitions.len(),
        " OR ",
    );
    let authority_clauses = Sql::repeat(
        "(a.profile = ? AND a.partition = ?)",
        descriptor.partitions.len(),
        " OR ",
    );
    let sql = crate::sql!(
        "SELECT d.id, d.profile, d.partition, d.state, u.attribute FROM optimistic_index_documents AS d LEFT JOIN optimistic_uncertain_attributes AS u ON u.document_id = d.id WHERE ({current_clauses}) OR EXISTS (SELECT 1 FROM index_documents AS a WHERE a.record_key = d.record_key AND ({authority_clauses})) ORDER BY d.id, u.attribute",
        current_clauses,
        authority_clauses
    );
    let mut parameters = Vec::with_capacity(descriptor.partitions.len() * 4);
    for _ in 0..2 {
        for partition in &descriptor.partitions {
            parameters.push(text(descriptor.profile.token().as_str()));
            parameters.push(text(partition.partition.as_str()));
        }
    }
    let rows = driver::query(connection, &sql, parameters)?;
    let mut status = OptimisticQueryStatus {
        has_shadow: !rows.is_empty(),
        incomplete: false,
        uncertain_ids: Vec::new(),
    };
    let mut uncertainty: HashMap<(i64, Token), Vec<String>> = HashMap::new();
    for row in rows {
        if row.len() != 5 {
            return Err(invariant());
        }
        let profile = Profile::new(Token::new(required_text(&row, 1)?).map_err(|_| invariant())?);
        let partition = Token::new(required_text(&row, 2)?).map_err(|_| invariant())?;
        let current_scope = query.includes_scope(&profile, &partition);
        let state = OptimisticIndexDocumentState::try_from(required_i64(&row, 3)?)?;
        if current_scope && state == OptimisticIndexDocumentState::Incomplete {
            status.incomplete = true;
        }
        if current_scope && let Some(attribute) = nullable_text(&row, 4)? {
            uncertainty
                .entry((required_i64(&row, 0)?, partition))
                .or_default()
                .push(attribute);
        }
    }
    for ((id, partition), attributes) in uncertainty {
        let uncertainty = parse_optimistic_uncertainty(attributes)?;
        if query
            .dependent_attributes(&partition)
            .iter()
            .any(|attribute| uncertainty.affects(attribute))
        {
            status.incomplete = true;
            status.uncertain_ids.push(id);
        }
    }
    status.uncertain_ids.sort_unstable();
    Ok(status)
}

fn compile_predicate_sql(query: &ValidatedIndexQuery) -> (Sql, Vec<Value>) {
    compile_predicate_selection(query, &[], false)
}

fn compile_predicate_selection(
    query: &ValidatedIndexQuery,
    excluded_optimistic: &[i64],
    include_sort: bool,
) -> (Sql, Vec<Value>) {
    let descriptor = query.as_query();
    let mut compiler = SqlPredicateCompiler::new(excluded_optimistic);
    let roots = descriptor
        .partitions
        .iter()
        .map(|partition| {
            compiler.compile(
                &partition.predicate,
                &descriptor.profile,
                &partition.partition,
            )
        })
        .collect::<Vec<_>>();
    let matches = compiler.next_name();
    let union = Sql::join(
        roots
            .iter()
            .map(|root| crate::sql!("SELECT source, document_id FROM {root}", root)),
        " UNION ",
    );
    compiler.ctes.push(crate::sql!(
        "{matches}(source, document_id) AS MATERIALIZED ({union})",
        matches,
        union
    ));
    let hits = compiler.next_name();
    compiler
        .parameters
        .push(text(descriptor.sort_attribute.as_str()));
    compiler
        .parameters
        .push(text(descriptor.sort_attribute.as_str()));
    // Drive the join from matching IDs and point-probe the sort-fact primary key.
    // Without both constraints Turso prefers the (attribute, value, document_id)
    // lookup index using only attribute, rescanning all sort facts for each match.
    // The composite primary keys are part of the validated storage schema.
    compiler.ctes.push(crate::sql!("{hits}(record_key, value) AS MATERIALIZED (SELECT d.record_key, s.value FROM {matches} AS m CROSS JOIN index_documents AS d ON m.source = 0 AND d.id = m.document_id CROSS JOIN sort_facts AS s INDEXED BY sqlite_autoindex_sort_facts_1 ON s.document_id = m.document_id AND s.attribute = ? UNION ALL SELECT d.record_key, s.value FROM {matches} AS m CROSS JOIN optimistic_index_documents AS d ON m.source = 1 AND d.id = m.document_id CROSS JOIN optimistic_sort_facts AS s INDEXED BY sqlite_autoindex_optimistic_sort_facts_1 ON s.document_id = m.document_id AND s.attribute = ?)", hits, matches));
    compiler
        .parameters
        .push(Value::from_i64(i64::from(descriptor.limit)));
    let sort_direction = match descriptor.sort_direction {
        SortDirection::Asc => "ASC",
        SortDirection::Desc => "DESC",
    };
    let tie_direction = match descriptor.tie_break_direction {
        SortDirection::Asc => "ASC",
        SortDirection::Desc => "DESC",
    };
    let sort_selection = if include_sort { ", value" } else { "" };
    let sql = crate::sql!(
        "WITH {ctes} SELECT record_key{sort_selection} FROM {hits} ORDER BY value {sort_direction}, record_key {tie_direction} LIMIT ?",
        ctes = Sql::join(&compiler.ctes, ", "),
        sort_selection,
        hits,
        sort_direction,
        tie_direction
    );
    (sql, compiler.parameters)
}

// Keep every set-algebra CTE materialized. The pinned Turso planner otherwise
// re-enters compound-query coroutines for joined rows, repeatedly evaluating
// the same child sets (millions of VM steps even on a small local corpus).
// Probe optimistic facts by their document-leading primary keys: joining a
// popular fact to the materialized optimistic set otherwise rescans that set
// for every matching fact. Conjunctions keep one scoped positive seed and
// point-probe residual facts instead of materializing every posting list.
// Application predicates remain unchanged in the IR.
struct SqlPredicateCompiler {
    ctes: Vec<Sql>,
    parameters: Vec<Value>,
    names: Ordinals,
}

impl SqlPredicateCompiler {
    fn new(excluded_optimistic: &[i64]) -> Self {
        let exclusion = if excluded_optimistic.is_empty() {
            Sql::new()
        } else {
            crate::sql!(
                " AND o.id NOT IN ({placeholders})",
                placeholders = sql_placeholders(excluded_optimistic.len())
            )
        };
        Self {
            ctes: vec![crate::sql!(
                "optimistic_documents(document_id, record_key, profile, partition) AS MATERIALIZED (SELECT o.id, o.record_key, o.profile, o.partition FROM optimistic_index_documents AS o WHERE o.state = 0{exclusion})",
                exclusion
            )],
            parameters: excluded_optimistic
                .iter()
                .copied()
                .map(Value::from_i64)
                .collect(),
            names: Ordinals::new(),
        }
    }

    fn next_name(&mut self) -> Sql {
        Sql::numbered("expr_", self.names.take())
    }

    fn compile(&mut self, expr: &PredicateExpr, profile: &Profile, partition: &Token) -> Sql {
        if let Some((seed, terms)) = conjunction::split(expr) {
            return self.conjunction(seed, &terms, profile, partition);
        }
        if matches!(expr, PredicateExpr::Or(_, _))
            && let Some((attribute, values)) = alternatives::exact_alternatives(expr)
        {
            return self.exact(attribute, &values, profile, partition);
        }
        match expr {
            PredicateExpr::All => self.universe(profile, partition),
            PredicateExpr::None => {
                let name = self.next_name();
                self.ctes.push(crate::sql!(
                    "{name}(source, document_id) AS MATERIALIZED (SELECT 0, 0 WHERE 0)",
                    name
                ));
                name
            }
            PredicateExpr::Exact { attribute, value } => {
                self.exact(attribute, &[value], profile, partition)
            }
            PredicateExpr::ExactExists { attribute } => {
                let name = self.next_name();
                for _ in 0..2 {
                    self.parameters.push(text(profile.token().as_str()));
                    self.parameters.push(text(partition.as_str()));
                    self.parameters.push(text(attribute.as_str()));
                }
                self.ctes.push(crate::sql!("{name}(source, document_id) AS MATERIALIZED (SELECT 0, f.document_id FROM exact_facts AS f JOIN index_documents AS d ON d.id = f.document_id WHERE d.state = 0 AND NOT EXISTS (SELECT 1 FROM optimistic_index_documents AS o WHERE o.record_key = d.record_key) AND d.profile = ? AND d.partition = ? AND f.attribute = ? UNION SELECT 1, f.document_id FROM optimistic_documents AS d CROSS JOIN optimistic_exact_facts AS f INDEXED BY sqlite_autoindex_optimistic_exact_facts_1 ON f.document_id = d.document_id WHERE d.profile = ? AND d.partition = ? AND f.attribute = ?)", name));
                name
            }
            PredicateExpr::I64Range {
                attribute,
                lower,
                upper,
            } => {
                let name = self.next_name();
                let mut range = Sql::new();
                if let Some(bound) = lower {
                    let (operator, _) = sql_bound(*bound, true);
                    range.push(crate::sql!(" AND f.value {operator} ?", operator));
                }
                if let Some(bound) = upper {
                    let (operator, _) = sql_bound(*bound, false);
                    range.push(crate::sql!(" AND f.value {operator} ?", operator));
                }
                for _ in 0..2 {
                    self.parameters.push(text(profile.token().as_str()));
                    self.parameters.push(text(partition.as_str()));
                    self.parameters.push(text(attribute.as_str()));
                    if let Some(bound) = lower {
                        self.parameters
                            .push(Value::from_i64(sql_bound(*bound, true).1));
                    }
                    if let Some(bound) = upper {
                        self.parameters
                            .push(Value::from_i64(sql_bound(*bound, false).1));
                    }
                }
                self.ctes.push(crate::sql!("{name}(source, document_id) AS MATERIALIZED (SELECT 0, f.document_id FROM integer_facts AS f JOIN index_documents AS d ON d.id = f.document_id WHERE d.state = 0 AND NOT EXISTS (SELECT 1 FROM optimistic_index_documents AS o WHERE o.record_key = d.record_key) AND d.profile = ? AND d.partition = ? AND f.attribute = ?{range} UNION SELECT 1, f.document_id FROM optimistic_documents AS d CROSS JOIN optimistic_integer_facts AS f INDEXED BY sqlite_autoindex_optimistic_integer_facts_1 ON f.document_id = d.document_id WHERE d.profile = ? AND d.partition = ? AND f.attribute = ?{range})", name, range));
                name
            }
            PredicateExpr::After {
                attribute,
                value,
                key,
                direction,
                tie_direction,
            } => {
                let name = self.next_name();
                let cmp = if *direction == SortDirection::Asc {
                    ">"
                } else {
                    "<"
                };
                let tie = if *tie_direction == SortDirection::Asc {
                    ">"
                } else {
                    "<"
                };
                for _ in 0..2 {
                    self.parameters.extend([
                        text(profile.token().as_str()),
                        text(partition.as_str()),
                        text(attribute.as_str()),
                        Value::from_i64(*value),
                        Value::from_i64(*value),
                        text(key.as_str()),
                    ]);
                }
                self.ctes.push(crate::sql!("{name}(source, document_id) AS MATERIALIZED (SELECT 0, f.document_id FROM sort_facts f JOIN index_documents d ON d.id = f.document_id WHERE d.state = 0 AND NOT EXISTS (SELECT 1 FROM optimistic_index_documents o WHERE o.record_key = d.record_key) AND d.profile = ? AND d.partition = ? AND f.attribute = ? AND (f.value {cmp} ? OR (f.value = ? AND d.record_key {tie} ?)) UNION SELECT 1, f.document_id FROM optimistic_documents d CROSS JOIN optimistic_sort_facts f INDEXED BY sqlite_autoindex_optimistic_sort_facts_1 ON f.document_id = d.document_id WHERE d.profile = ? AND d.partition = ? AND f.attribute = ? AND (f.value {cmp} ? OR (f.value = ? AND d.record_key {tie} ?)))", name, cmp, tie));
                name
            }
            PredicateExpr::And(left, right) | PredicateExpr::Or(left, right) => {
                // Every child set is already confined to this scope. Therefore
                // A ∩ (U − B) = A − B: do not enumerate U for negated conjuncts.
                let (left, right, operator) = match (expr, left.as_ref(), right.as_ref()) {
                    (PredicateExpr::And(_, _), left, PredicateExpr::Not(right)) => {
                        (left, right.as_ref(), "EXCEPT")
                    }
                    (PredicateExpr::And(_, _), PredicateExpr::Not(left), right) => {
                        (right, left.as_ref(), "EXCEPT")
                    }
                    (PredicateExpr::And(_, _), left, right) => (left, right, "INTERSECT"),
                    (_, left, right) => (left, right, "UNION"),
                };
                let left = self.compile(left, profile, partition);
                let right = self.compile(right, profile, partition);
                let name = self.next_name();
                self.ctes.push(crate::sql!("{name}(source, document_id) AS MATERIALIZED (SELECT source, document_id FROM {left} {operator} SELECT source, document_id FROM {right})", name, left, operator, right));
                name
            }
            PredicateExpr::Not(expr) => {
                let universe = self.universe(profile, partition);
                let child = self.compile(expr, profile, partition);
                let name = self.next_name();
                self.ctes.push(crate::sql!("{name}(source, document_id) AS MATERIALIZED (SELECT source, document_id FROM {universe} EXCEPT SELECT source, document_id FROM {child})", name, universe, child));
                name
            }
        }
    }

    fn conjunction(
        &mut self,
        seed: &PredicateExpr,
        terms: &[&PredicateExpr],
        profile: &Profile,
        partition: &Token,
    ) -> Sql {
        let seed = self.compile(seed, profile, partition);
        let mut branches = Vec::new();
        for (source, table, facts) in [
            ("0", "index_documents", conjunction::FactSource::Authority),
            (
                "1",
                "optimistic_index_documents",
                conjunction::FactSource::Optimistic,
            ),
        ] {
            let condition = terms
                .iter()
                .map(|expr| conjunction::condition(expr, facts, &mut self.parameters))
                .collect::<Vec<_>>();
            let condition = Sql::join(condition, " AND ");
            branches.push(crate::sql!("SELECT {source}, m.document_id FROM {seed} AS m CROSS JOIN {table} AS d ON d.id = m.document_id WHERE m.source = {source} AND ({condition})", source, seed, table, condition));
        }
        let name = self.next_name();
        self.ctes.push(crate::sql!(
            "{name}(source, document_id) AS MATERIALIZED ({branches})",
            name,
            branches = Sql::join(&branches, " UNION ALL ")
        ));
        name
    }

    fn exact(
        &mut self,
        attribute: &Token,
        values: &[&predicate_index::ExactValue],
        profile: &Profile,
        partition: &Token,
    ) -> Sql {
        if values.len() > 1 {
            return self.exact_alternatives(attribute, values, profile, partition);
        }
        let name = self.next_name();
        let condition = "= ?";
        for _ in 0..2 {
            self.parameters.push(text(profile.token().as_str()));
            self.parameters.push(text(partition.as_str()));
            self.parameters.push(text(attribute.as_str()));
            self.parameters.extend(
                values
                    .iter()
                    .map(|value| Value::from_blob(value.as_bytes().to_vec())),
            );
        }
        self.ctes.push(crate::sql!("{name}(source, document_id) AS MATERIALIZED (SELECT 0, f.document_id FROM exact_facts AS f JOIN index_documents AS d ON d.id = f.document_id WHERE d.state = 0 AND NOT EXISTS (SELECT 1 FROM optimistic_index_documents AS o WHERE o.record_key = d.record_key) AND d.profile = ? AND d.partition = ? AND f.attribute = ? AND f.value {condition} UNION SELECT 1, f.document_id FROM optimistic_documents AS d CROSS JOIN optimistic_exact_facts AS f INDEXED BY sqlite_autoindex_optimistic_exact_facts_1 ON f.document_id = d.document_id WHERE d.profile = ? AND d.partition = ? AND f.attribute = ? AND f.value {condition})", name, condition));
        name
    }

    /// Documents holding any of several values of one exact attribute, read
    /// from the values through the lookup index: one seek each. `f.value IN
    /// (...)` instead makes Turso read every fact of the attribute and test it
    /// against the whole list (500 channel ids: 110 ms instead of 5).
    fn exact_alternatives(
        &mut self,
        attribute: &Token,
        values: &[&predicate_index::ExactValue],
        profile: &Profile,
        partition: &Token,
    ) -> Sql {
        // Each value once: a repeated one would seek and read its facts again.
        let mut values = values.to_vec();
        values.sort_by(|left, right| left.as_bytes().cmp(right.as_bytes()));
        values.dedup_by(|left, right| left.as_bytes() == right.as_bytes());
        let wanted = self.next_name();
        self.parameters.extend(
            values
                .iter()
                .map(|value| Value::from_blob(value.as_bytes().to_vec())),
        );
        self.ctes.push(crate::sql!(
            "{wanted}(value) AS MATERIALIZED (VALUES {rows})",
            wanted,
            rows = Sql::repeat("(?)", values.len(), ", ")
        ));
        let name = self.next_name();
        self.parameters.extend([
            text(attribute.as_str()),
            text(profile.token().as_str()),
            text(partition.as_str()),
            text(profile.token().as_str()),
            text(partition.as_str()),
            text(attribute.as_str()),
        ]);
        self.ctes.push(crate::sql!("{name}(source, document_id) AS MATERIALIZED (SELECT 0, f.document_id FROM {wanted} AS w CROSS JOIN exact_facts AS f INDEXED BY exact_facts_lookup_idx ON f.attribute = ? AND f.value = w.value CROSS JOIN index_documents AS d ON d.id = f.document_id WHERE d.state = 0 AND NOT EXISTS (SELECT 1 FROM optimistic_index_documents AS o WHERE o.record_key = d.record_key) AND d.profile = ? AND d.partition = ? UNION SELECT 1, f.document_id FROM optimistic_documents AS d CROSS JOIN optimistic_exact_facts AS f INDEXED BY sqlite_autoindex_optimistic_exact_facts_1 ON f.document_id = d.document_id WHERE d.profile = ? AND d.partition = ? AND f.attribute = ? AND f.value IN (SELECT value FROM {wanted}))", name, wanted));
        name
    }

    fn universe(&mut self, profile: &Profile, partition: &Token) -> Sql {
        let name = self.next_name();
        for _ in 0..2 {
            self.parameters.push(text(profile.token().as_str()));
            self.parameters.push(text(partition.as_str()));
        }
        // Apply scope before materialization, using the validated scope index.
        // Any shadow still suppresses authority, including a shadow that moved
        // outside this scope or whose facts are excluded as uncertain.
        self.ctes.push(crate::sql!("{name}(source, document_id) AS MATERIALIZED (SELECT 0, d.id FROM index_documents AS d INDEXED BY index_documents_scope_idx WHERE d.profile = ? AND d.partition = ? AND d.state = 0 AND NOT EXISTS (SELECT 1 FROM optimistic_index_documents AS o WHERE o.record_key = d.record_key) UNION ALL SELECT 1, d.document_id FROM optimistic_documents AS d WHERE d.profile = ? AND d.partition = ?)", name));
        name
    }
}

fn sql_bound(bound: RangeBound, lower: bool) -> (&'static str, i64) {
    match (lower, bound) {
        (true, RangeBound::Inclusive(value)) => (">=", value),
        (true, RangeBound::Exclusive(value)) => (">", value),
        (false, RangeBound::Inclusive(value)) => ("<=", value),
        (false, RangeBound::Exclusive(value)) => ("<", value),
    }
}

/// Carry a cache written by a migratable older format forward.
///
/// Records and the derived rows they feed are refetchable, so they are dropped
/// as a reset drops them, table by table, except what a reset keeps: the
/// identity and authority records and the identity metadata of every
/// record, read in that format and rewritten in this one. Queued mutations and their optimistic layers are kept,
/// which is why this is not a physical reset. The stored schema is made
/// unreadable, so the adoption after the open resets the cache in place and
/// takes the projections the previous format composed. The namespace moves to
/// this build inside the same transaction, so an interrupted migration leaves the
/// previous state intact and is retried on the next open.
fn migrate_previous_format(
    connection: &Db,
    scope: &str,
    previous_namespace: &str,
) -> Result<(), TursoStorageError> {
    let Some(format) = migratable_format(scope, previous_namespace) else {
        return Err(TursoStorageError::reset(PhysicalResetReason::Compatibility));
    };
    let decode = match format {
        3 => decode_format_3_record,
        _ => return Err(TursoStorageError::reset(PhysicalResetReason::Compatibility)),
    };
    driver::write_transaction(connection, driver::Durability::Cache, || {
        // The adoption after the open resets the cache in place, which takes
        // the shadows and overlays the previous format composed too.
        schema_store::mark_unreadable(connection)?;
        let identity = schema_store::keep_identity(connection, decode)?;
        schema_store::clear_records(connection)?;
        schema_store::restore_kept_identity(connection, &identity)?;
        driver::execute(
            connection,
            "UPDATE meta SET value = ?1 WHERE key = 'namespace'",
            vec![text(&cache_namespace(scope))],
        )?;
        Ok(())
    })
    .map_err(TursoStorageError::initialization)
}

/// The previous cache format `namespace` names, when it is `scope`'s under
/// any schema compatibility epoch and opening carries it forward.
fn migratable_format(scope: &str, namespace: &str) -> Option<u32> {
    namespace_versions(scope, namespace)
        .map(|(_, format)| format)
        .filter(|format| MIGRATABLE_CACHE_FORMAT_VERSIONS.contains(format))
}

/// Rejects a file that another scope wrote, or a cache format this build
/// cannot carry forward, before any upgrade step commits to it: such a file
/// resets as written.
fn check_owner(connection: &Db, scope: &str) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        "SELECT key, value FROM meta WHERE key IN ('namespace', 'scope') ORDER BY key ASC",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let [namespace, stored_scope] = rows.as_slice() else {
        return Err(TursoStorageError::reset(PhysicalResetReason::Compatibility));
    };
    let namespace = meta_value(namespace, "namespace")?;
    let owned = meta_value(stored_scope, "scope")? == scope
        && namespace_versions(scope, &namespace).is_some_and(|(_, format)| {
            format == CACHE_FORMAT_VERSION || MIGRATABLE_CACHE_FORMAT_VERSIONS.contains(&format)
        });
    owned
        .then_some(())
        .ok_or_else(|| TursoStorageError::reset(PhysicalResetReason::Compatibility))
}

/// The value of a `meta` row read as `key, value`, which must be `key`'s.
fn meta_value(row: &[Value], key: &str) -> Result<String, TursoStorageError> {
    match (required_text(row, 0), required_text(row, 1)) {
        (Ok(found), Ok(value)) if found == key => Ok(value),
        _ => Err(TursoStorageError::reset(PhysicalResetReason::Compatibility)),
    }
}

/// Opens a database on a connection whose COMMITs do not flush (the
/// browser's), resetting an older storage version. Its durable writes, such
/// as the queued writes' Mail attachment fact batch, flush through
/// `wal_flush` before it returns, as the storage's own do.
#[cfg(any(test, target_arch = "wasm32"))]
fn initialize_deferred(
    connection: Arc<turso_core::Connection>,
    wal_flush: driver::WalFlush,
    scope: &str,
    fresh: bool,
) -> Result<Initialized, TursoStorageError> {
    let connection = Db::uncached(connection).with_wal_flush(wal_flush);
    initialize(&connection, scope, fresh, OlderStorage::Reset)
}

/// What opening an existing or fresh database changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Initialized {
    /// A previous cache format was carried forward; native owners compact
    /// after opening.
    format_migrated: bool,
    /// The storage version an older database was upgraded from.
    storage_upgraded_from: Option<u32>,
    /// The batch of Mail attachment facts to write next; `None` once every
    /// document has them, as in a new database.
    attachment_facts: Option<mail_attachments::Position>,
}

/// What one call of [`TursoStorage::write_attachment_facts`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachmentFactsStep {
    /// The Mail documents its batch read, or the Mail shadows it marked.
    pub documents: u64,
    /// Whether no batch is left to write. Shadows the last one marked may be
    /// left ([`PredicateIndexStorage::doubted_shadows`]).
    pub done: bool,
}

/// What opening does with a file written at an older storage version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OlderStorage {
    /// Runs the registered upgrade steps: a native file keeps its path
    /// across builds.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "only native opens upgrade")
    )]
    Upgrade,
    /// Resets it as incompatible. A browser database's name embeds the
    /// storage version (`cache_core::codec::cache_database_name`), so an older
    /// version under the current name was not written by the build that named
    /// it.
    #[cfg_attr(
        all(not(target_arch = "wasm32"), not(test)),
        expect(dead_code, reason = "only the browser open resets older versions")
    )]
    Reset,
}

/// Validates or initializes a database, first upgrading one written at an
/// older storage version in place when `older` allows it.
fn initialize(
    connection: &Db,
    scope: &str,
    fresh: bool,
    older: OlderStorage,
) -> Result<Initialized, TursoStorageError> {
    enable_foreign_keys(connection).map_err(TursoStorageError::initialization)?;
    if fresh {
        driver::write_transaction(connection, driver::Durability::Cache, || {
            for sql in fresh_schema_statements() {
                driver::execute(connection, sql, Vec::new())?;
            }
            driver::execute(
                connection,
                "INSERT INTO meta (key, value) VALUES ('scope', ?1)",
                vec![text(scope)],
            )?;
            driver::execute(
                connection,
                "INSERT INTO meta (key, value) VALUES ('namespace', ?1)",
                vec![text(&cache_namespace(scope))],
            )?;
            driver::execute(
                connection,
                "INSERT INTO meta (key, value) VALUES ('storage_schema_version', ?1)",
                vec![text(&STORAGE_SCHEMA_VERSION.to_string())],
            )?;
            save_search_projection_version(connection)?;
            calendar::save_projection_version(connection)?;
            channel_timeline::save_projection_version(connection)?;
            page_retention::save_version(connection)?;
            derived_sorts::save_version(connection)?;
            Ok(())
        })
        .map_err(TursoStorageError::initialization)?;
        enable_foreign_keys(connection).map_err(TursoStorageError::initialization)?;
        if !has_fresh_schema(connection)? {
            validate_frozen_schema(connection)?;
        }
        return Ok(Initialized::default());
    }

    // Ordinary reopen only validates compatibility and pending writes. A changed
    // derived projection performs one bounded rebuild before serving queries.
    // An older storage version is upgraded first, so the checks below hold the
    // upgraded file to exactly what a fresh file has; one this scope does not
    // own is never upgraded. A schema identical to the one this build creates
    // passed the structural and statement checks in this build's tests, so
    // only a different schema pays for them again.
    let storage_upgraded_from = match older {
        OlderStorage::Upgrade => {
            check_owner(connection, scope)?;
            migration::upgrade(connection)?
        }
        OlderStorage::Reset => None,
    };
    let fresh_schema = has_fresh_schema(connection)?;
    if !fresh_schema {
        validate_frozen_schema(connection)?;
    }
    let metadata = driver::query(
        connection,
        "SELECT key, value FROM meta WHERE key IN ('scope', 'namespace', 'storage_schema_version') ORDER BY key ASC",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let expected = [
        ("namespace", cache_namespace(scope)),
        ("scope", scope.to_owned()),
        ("storage_schema_version", STORAGE_SCHEMA_VERSION.to_string()),
    ];
    if metadata.len() != expected.len() {
        return Err(TursoStorageError::reset(PhysicalResetReason::Compatibility));
    }
    let mut previous_namespace = None;
    for (row, (expected_key, expected_value)) in metadata.iter().zip(expected) {
        let key = required_text(row, 0)
            .map_err(|_| TursoStorageError::reset(PhysicalResetReason::Compatibility))?;
        let value = required_text(row, 1)
            .map_err(|_| TursoStorageError::reset(PhysicalResetReason::Compatibility))?;
        if key != expected_key {
            return Err(TursoStorageError::reset(PhysicalResetReason::Compatibility));
        }
        if value != expected_value {
            // Only the namespace may differ: by its epoch, or for a
            // migratable format.
            if key != "namespace" {
                return Err(TursoStorageError::reset(PhysicalResetReason::Compatibility));
            }
            previous_namespace = Some(value.to_owned());
        }
    }
    let format_migrated = match previous_namespace {
        Some(previous_namespace)
            if namespace_versions(scope, &previous_namespace)
                .is_some_and(|(_, format)| format == CACHE_FORMAT_VERSION) =>
        {
            schema_store::leave_epoch(connection, &cache_namespace(scope))?;
            false
        }
        Some(previous_namespace) => {
            migrate_previous_format(connection, scope, &previous_namespace)?;
            true
        }
        None => false,
    };
    if !fresh_schema {
        validate_statements(connection)?;
    }
    validate_queue_consistency(connection)?;
    validate_optimistic_shadow_consistency(connection)?;
    page_retention::compact_legacy_pages(connection)?;
    let attachment_facts = mail_attachments::open(connection)?;
    ensure_search_projection_version(connection)?;
    calendar::ensure_projection_version(connection)?;
    channel_timeline::ensure_projection_version(connection)?;
    people_sql::open(connection)?;
    Ok(Initialized {
        format_migrated,
        storage_upgraded_from,
        attachment_facts,
    })
}

/// The digest of `sqlite_schema` in a database this build creates; see
/// [`schema_digest`]. `fresh_database_has_the_pinned_schema_digest` fails with
/// the new value whenever the schema or how turso records it changes.
const FRESH_SCHEMA_DIGEST: u128 = 0xb0fecd08886c56456766bacf931ca68a;

/// Whether the database holds exactly the schema this build creates.
/// Every statement that creates a fresh file's schema, in order.
fn fresh_schema_statements() -> impl Iterator<Item = &'static str> {
    CREATE_SCHEMA
        .into_iter()
        .chain(calendar::CREATE_SCHEMA)
        .chain(channel_timeline::CREATE_SCHEMA)
        .chain([schema_store::CREATE_TABLE])
        .chain(sync::CREATE_SCHEMA)
}

fn has_fresh_schema(connection: &Db) -> Result<bool, TursoStorageError> {
    Ok(schema_digest(connection)? == Some(FRESH_SCHEMA_DIGEST))
}

/// FNV-1a over every `sqlite_schema` row's type, name, table and SQL, in a
/// fixed order. Root pages are left out: they differ between databases with
/// the same schema. `None` when a column holds something other than text or
/// null, which no schema this build accepts has.
fn schema_digest(connection: &Db) -> Result<Option<u128>, TursoStorageError> {
    const OFFSET: u128 = 0x6c62272e07bb014262b821756295c58d;
    const PRIME: u128 = 0x0000000001000000000000000000013b;
    fn feed(hash: &mut u128, bytes: &[u8]) {
        for byte in bytes {
            *hash ^= u128::from(*byte);
            *hash = hash.wrapping_mul(PRIME);
        }
    }
    let rows = driver::query(
        connection,
        "SELECT type, name, tbl_name, sql FROM sqlite_schema ORDER BY type ASC, name ASC",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let mut hash = OFFSET;
    feed(&mut hash, &(rows.len() as u64).to_le_bytes());
    for row in &rows {
        if row.len() != 4 {
            return Ok(None);
        }
        for value in row {
            match value {
                Value::Null => feed(&mut hash, &[0]),
                Value::Text(text) => {
                    let text = text.as_str().as_bytes();
                    feed(&mut hash, &[1]);
                    feed(&mut hash, &(text.len() as u64).to_le_bytes());
                    feed(&mut hash, text);
                }
                _ => return Ok(None),
            }
        }
    }
    Ok(Some(hash))
}

/// Prepares every statement the storage runs, so a schema that cannot run
/// them requests a reset at open instead of failing a later read or write.
fn validate_statements(connection: &Db) -> Result<(), TursoStorageError> {
    for sql in [
        RECORD_GET,
        RECORD_UPSERT,
        RECORD_DELETE,
        SEARCH_ROWID,
        SEARCH_DELETE,
        SEARCH_UPSERT,
        SEARCH_LOAD,
        SEARCH_BROWSE,
        SEARCH_BROWSE_AFTER,
        INDEX_DOCUMENT_UPSERT,
        INDEX_DOCUMENT_ID,
        INDEX_DOCUMENT_DELETE,
        EXACT_FACT_INSERT,
        INTEGER_FACT_INSERT,
        SORT_FACT_INSERT,
        QUEUE_INSERT,
        LAYER_INSERT,
        QUEUE_SELECT,
        QUEUE_HEAD_SELECT,
        ORPHAN_LAYER_SELECT,
        CLAIM_SELECT,
        REQUIRE_LAYER_SELECT,
        QUEUE_DIAGNOSTICS_SELECT,
        OPTIMISTIC_INDEX_DOCUMENT_INSERT,
        OPTIMISTIC_INDEX_DOCUMENT_DELETE,
        OPTIMISTIC_INDEX_DOCUMENT_ANY,
        OPTIMISTIC_EXACT_FACT_INSERT,
        OPTIMISTIC_INTEGER_FACT_INSERT,
        OPTIMISTIC_SORT_FACT_INSERT,
        OPTIMISTIC_UNCERTAINTY_INSERT,
    ] {
        driver::validate(connection, sql).map_err(TursoStorageError::initialization)?;
    }
    for sql in INDEX_FACTS_DELETE
        .into_iter()
        .chain(calendar::VALIDATED_SQL)
        .chain(sync::VALIDATED_SQL)
        .chain(channel_timeline::VALIDATED_SQL)
    {
        driver::validate(connection, sql).map_err(TursoStorageError::initialization)?;
    }
    Ok(())
}

fn save_search_projection_version(connection: &Db) -> Result<(), TursoStorageError> {
    driver::execute(
        connection,
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        vec![
            text(QUICK_ACCESS_PROJECTION_VERSION_KEY),
            text(&QUICK_ACCESS_PROJECTION_VERSION.to_string()),
        ],
    )?;
    Ok(())
}

fn ensure_search_projection_version(connection: &Db) -> Result<(), TursoStorageError> {
    let versions = driver::query(
        connection,
        "SELECT value FROM meta WHERE key = ?1",
        vec![text(QUICK_ACCESS_PROJECTION_VERSION_KEY)],
    )?;
    if let [row] = versions.as_slice()
        && required_text(row, 0)? == QUICK_ACCESS_PROJECTION_VERSION.to_string()
    {
        return Ok(());
    }

    // Regenerate disposable search rows atomically without replacing normalized
    // records, the data generation marker, or pending optimistic mutations.
    driver::write_transaction(connection, driver::Durability::Cache, || {
        driver::execute(
            connection,
            "DELETE FROM search_documents WHERE profile = ?1",
            vec![text(SearchProfile::QuickAccessV1.as_str())],
        )?;
        for typename in QUICK_ACCESS_TYPENAMES {
            let mut last_id: Option<String> = None;
            loop {
                let (sql, parameters) = match last_id.as_ref() {
                    Some(id) => (
                        SEARCH_REBUILD_RECORDS_AFTER,
                        vec![
                            text(typename),
                            text(id),
                            Value::from_i64(SEARCH_REBUILD_BATCH_SIZE),
                        ],
                    ),
                    None => (
                        SEARCH_REBUILD_RECORDS,
                        vec![text(typename), Value::from_i64(SEARCH_REBUILD_BATCH_SIZE)],
                    ),
                };
                let rows = driver::query(connection, sql, parameters)?;
                if rows.is_empty() {
                    break;
                }
                let mut projected = Vec::new();
                for row in rows {
                    let key = RecordKey {
                        typename: (*typename).to_owned(),
                        id: required_text(&row, 0)?,
                    };
                    let record = decode_record(&required_blob(&row, 1)?)
                        .map_err(|_| TursoStorageError::reset(PhysicalResetReason::Codec))?;
                    for document in project_search_documents(&key.clone().into_entity()?, &record) {
                        projected.push((key.clone(), document));
                    }
                    last_id = Some(key.id);
                }
                let documents = projected
                    .iter()
                    .map(|(key, document)| (key, document))
                    .collect::<Vec<_>>();
                upsert_search_documents_batch(connection, &documents)?;
            }
        }
        save_search_projection_version(connection)
    })
}

fn enable_foreign_keys(connection: &Db) -> Result<(), TursoStorageError> {
    driver::execute(connection, "PRAGMA foreign_keys = ON", Vec::new())?;
    let rows = driver::query(connection, "PRAGMA foreign_keys", Vec::new())?;
    if rows.len() == 1 && required_i64(&rows[0], 0)? == 1 {
        Ok(())
    } else {
        Err(TursoStorageError::reset(PhysicalResetReason::Invariant))
    }
}

#[derive(Clone, Copy)]
struct ColumnSpec {
    name: &'static str,
    declared_type: &'static str,
    not_null: bool,
    default_zero: bool,
    primary_key_position: i64,
}

const META_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "key",
        declared_type: "TEXT",
        not_null: false,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "value",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
];

const RECORD_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "__typename",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "id",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 2,
    },
    ColumnSpec {
        name: "value",
        declared_type: "BLOB",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
];

const SEARCH_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "profile",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "__typename",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 2,
    },
    ColumnSpec {
        name: "id",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 3,
    },
    ColumnSpec {
        name: "bucket",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "search_text",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "timestamp_ms",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "source_hash",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
];

const MUTATION_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        declared_type: "INTEGER",
        not_null: false,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "uuid",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "superseded",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: true,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "query",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "operation_name",
        declared_type: "TEXT",
        not_null: false,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "variables_json",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "identity",
        declared_type: "TEXT",
        not_null: false,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "attempt_count",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: true,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "next_attempt_at_ms",
        declared_type: "INTEGER",
        not_null: false,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "lease_owner",
        declared_type: "TEXT",
        not_null: false,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "lease_generation",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: true,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "lease_expires_at_ms",
        declared_type: "INTEGER",
        not_null: false,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "last_error",
        declared_type: "TEXT",
        not_null: false,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "created_at_ms",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
];

const OPTIMISTIC_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "mutation_id",
        declared_type: "INTEGER",
        not_null: false,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "optimistic_data_json",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "normalized_updates",
        declared_type: "BLOB",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
];

const INDEX_DOCUMENT_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        declared_type: "INTEGER",
        not_null: false,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "record_key",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "profile",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "partition",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "state",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
];

const EXACT_FACT_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "document_id",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "attribute",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 2,
    },
    ColumnSpec {
        name: "value",
        declared_type: "BLOB",
        not_null: true,
        default_zero: false,
        primary_key_position: 3,
    },
];

const INTEGER_FACT_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "document_id",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "attribute",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 2,
    },
    ColumnSpec {
        name: "value",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 3,
    },
];

const SORT_FACT_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "document_id",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "attribute",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 2,
    },
    ColumnSpec {
        name: "value",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
];

const OPTIMISTIC_INDEX_DOCUMENT_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        declared_type: "INTEGER",
        not_null: false,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "owner_mutation_id",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "record_key",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "profile",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "partition",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "state",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 0,
    },
    ColumnSpec {
        name: "incomplete_kind",
        declared_type: "INTEGER",
        not_null: false,
        default_zero: false,
        primary_key_position: 0,
    },
];

const OPTIMISTIC_UNCERTAIN_ATTRIBUTE_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "document_id",
        declared_type: "INTEGER",
        not_null: true,
        default_zero: false,
        primary_key_position: 1,
    },
    ColumnSpec {
        name: "attribute",
        declared_type: "TEXT",
        not_null: true,
        default_zero: false,
        primary_key_position: 2,
    },
];

fn validate_frozen_schema(connection: &Db) -> Result<(), TursoStorageError> {
    validate_allowed_schema_objects(connection)?;
    validate_table_columns(connection, "meta", META_COLUMNS)?;
    validate_table_columns(connection, "records", RECORD_COLUMNS)?;
    validate_table_columns(connection, "search_documents", SEARCH_COLUMNS)?;
    validate_table_columns(connection, "mutation_queue", MUTATION_COLUMNS)?;
    validate_table_columns(connection, "optimistic_layers", OPTIMISTIC_COLUMNS)?;
    validate_table_columns(connection, "index_documents", INDEX_DOCUMENT_COLUMNS)?;
    validate_table_columns(connection, "exact_facts", EXACT_FACT_COLUMNS)?;
    validate_table_columns(connection, "integer_facts", INTEGER_FACT_COLUMNS)?;
    validate_table_columns(connection, "sort_facts", SORT_FACT_COLUMNS)?;
    validate_table_columns(
        connection,
        "optimistic_index_documents",
        OPTIMISTIC_INDEX_DOCUMENT_COLUMNS,
    )?;
    validate_table_columns(connection, "optimistic_exact_facts", EXACT_FACT_COLUMNS)?;
    validate_table_columns(connection, "optimistic_integer_facts", INTEGER_FACT_COLUMNS)?;
    validate_table_columns(connection, "optimistic_sort_facts", SORT_FACT_COLUMNS)?;
    validate_table_columns(
        connection,
        "optimistic_uncertain_attributes",
        OPTIMISTIC_UNCERTAIN_ATTRIBUTE_COLUMNS,
    )?;
    validate_table_indexes(connection, "meta", &[(0, "key")])?;
    contact_search::validate_indexes(connection)?;
    validate_search_indexes(connection)?;
    validate_mutation_queue_indexes(connection)?;
    validate_table_indexes(connection, "optimistic_layers", &[])?;
    validate_predicate_indexes(connection)?;
    validate_optimistic_predicate_indexes(connection)?;
    schema_store::validate_schema(connection)?;
    validate_table_indexes(
        connection,
        "optimistic_uncertain_attributes",
        &[(0, "document_id"), (1, "attribute")],
    )?;
    validate_table_constraints(connection, "meta", false)?;
    validate_table_constraints(connection, "records", false)?;
    validate_table_constraints(connection, "search_documents", false)?;
    validate_table_constraints(connection, "mutation_queue", true)?;
    validate_table_constraints(connection, "optimistic_layers", false)?;
    validate_table_constraints(connection, "index_documents", false)?;
    validate_table_constraints(connection, "exact_facts", false)?;
    validate_table_constraints(connection, "integer_facts", false)?;
    validate_table_constraints(connection, "sort_facts", false)?;
    validate_table_constraints(connection, "optimistic_index_documents", false)?;
    validate_table_constraints(connection, "optimistic_exact_facts", false)?;
    validate_table_constraints(connection, "optimistic_integer_facts", false)?;
    validate_table_constraints(connection, "optimistic_sort_facts", false)?;
    validate_table_constraints(connection, "optimistic_uncertain_attributes", false)?;
    validate_no_foreign_keys(connection, "meta")?;
    validate_no_foreign_keys(connection, "records")?;
    validate_no_foreign_keys(connection, "search_documents")?;
    validate_no_foreign_keys(connection, "mutation_queue")?;
    validate_no_foreign_keys(connection, "index_documents")?;
    validate_optimistic_foreign_key(connection)?;
    validate_fact_foreign_key(connection, "exact_facts", "index_documents")?;
    validate_fact_foreign_key(connection, "integer_facts", "index_documents")?;
    validate_fact_foreign_key(connection, "sort_facts", "index_documents")?;
    validate_shadow_document_foreign_key(connection)?;
    validate_fact_foreign_key(
        connection,
        "optimistic_exact_facts",
        "optimistic_index_documents",
    )?;
    validate_fact_foreign_key(
        connection,
        "optimistic_integer_facts",
        "optimistic_index_documents",
    )?;
    validate_fact_foreign_key(
        connection,
        "optimistic_sort_facts",
        "optimistic_index_documents",
    )?;
    validate_fact_foreign_key(
        connection,
        "optimistic_uncertain_attributes",
        "optimistic_index_documents",
    )?;
    calendar::validate_schema(connection)?;
    sync::validate_schema(connection)?;
    channel_timeline::validate_schema(connection)
}

const SQLITE_SEQUENCE_TABLE: &str = "sqlite_sequence";
const TURSO_AUTOINCREMENT_TABLE: &str =
    "__turso_internal_seq___turso_internal_autoincrement_mutation_queue";

fn validate_allowed_schema_objects(connection: &Db) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        "SELECT type, name, sql FROM sqlite_schema ORDER BY type ASC, name ASC",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let expected = [
        "exact_facts",
        "index_documents",
        "integer_facts",
        "meta",
        "mutation_queue",
        "optimistic_exact_facts",
        "optimistic_index_documents",
        "optimistic_integer_facts",
        "optimistic_layers",
        "optimistic_sort_facts",
        "optimistic_uncertain_attributes",
        "records",
        "search_documents",
        "sort_facts",
    ];
    let named_indexes = [
        "exact_facts_lookup_idx",
        "index_documents_scope_idx",
        "integer_facts_lookup_idx",
        "index_documents_record_key_idx",
        "mutation_queue_created_at_ms_idx",
        "mutation_queue_current_uuid_idx",
        "optimistic_exact_facts_lookup_idx",
        "optimistic_index_documents_owner_idx",
        "optimistic_index_documents_record_key_idx",
        "optimistic_index_documents_scope_idx",
        "optimistic_integer_facts_lookup_idx",
        "optimistic_sort_facts_lookup_idx",
        "search_documents_browse_idx",
        contact_search::INDEX,
        "sort_facts_lookup_idx",
    ];
    let expected = expected
        .into_iter()
        .chain(calendar::TABLES)
        .chain(channel_timeline::TABLES)
        .chain([schema_store::TABLE])
        .chain(sync::TABLES)
        .collect::<Vec<_>>();
    let named_indexes = named_indexes
        .into_iter()
        .chain(calendar::NAMED_INDEXES)
        .chain(sync::NAMED_INDEXES)
        .chain(channel_timeline::NAMED_INDEXES)
        .collect::<Vec<_>>();
    let support = [SQLITE_SEQUENCE_TABLE, TURSO_AUTOINCREMENT_TABLE];
    let mut seen = vec![false; expected.len()];
    let mut named_index_seen = vec![false; named_indexes.len()];
    let mut support_seen = [false; 2];
    for row in rows {
        if row.len() != 3 {
            return Err(compatibility());
        }
        let object_type = required_text(&row, 0).map_err(|_| compatibility())?;
        let name = required_text(&row, 1).map_err(|_| compatibility())?;
        if let Some(position) = expected.iter().position(|expected| *expected == name) {
            if object_type != "table"
                || !matches!(row.get(2), Some(Value::Text(_)))
                || seen[position]
            {
                return Err(compatibility());
            }
            seen[position] = true;
            continue;
        }
        if object_type == "index" && matches!(row.get(2), Some(Value::Null)) {
            continue;
        }
        if let Some(position) = named_indexes.iter().position(|expected| *expected == name) {
            if object_type != "index"
                || !matches!(row.get(2), Some(Value::Text(_)))
                || named_index_seen[position]
            {
                return Err(compatibility());
            }
            named_index_seen[position] = true;
            continue;
        }
        if let Some(position) = support.iter().position(|expected| *expected == name) {
            if object_type != "table"
                || !matches!(row.get(2), Some(Value::Text(_)))
                || support_seen[position]
            {
                return Err(compatibility());
            }
            validate_support_table(connection, &name, position)?;
            support_seen[position] = true;
            continue;
        }
        return Err(compatibility());
    }
    if seen.into_iter().all(|present| present)
        && named_index_seen.into_iter().all(|present| present)
        && support_seen.into_iter().all(|present| present)
    {
        Ok(())
    } else {
        Err(compatibility())
    }
}

fn validate_support_table(
    connection: &Db,
    table: &str,
    support_position: usize,
) -> Result<(), TursoStorageError> {
    let escaped = table.replace('\'', "''");
    let rows = driver::query(
        connection,
        &UnreportedSql::new(format!("PRAGMA table_xinfo('{escaped}')")),
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let sqlite_sequence = [("name", "", 0, 0), ("seq", "", 0, 0)];
    let turso_autoincrement = [
        ("value", "INTEGER", 0, 1),
        ("is_called", "INTEGER", 0, 0),
        ("start", "INTEGER", 0, 0),
        ("inc", "INTEGER", 0, 0),
        ("min", "INTEGER", 0, 0),
        ("max", "INTEGER", 0, 0),
        ("cycle", "INTEGER", 0, 0),
    ];
    let expected: &[_] = match support_position {
        0 => &sqlite_sequence,
        1 => &turso_autoincrement,
        _ => return Err(compatibility()),
    };
    if rows.len() != expected.len() {
        return Err(compatibility());
    }
    for (position, (row, (expected_name, expected_type, expected_not_null, expected_pk))) in
        rows.iter().zip(expected).enumerate()
    {
        if row.len() != 7
            || required_i64(row, 0).ok() != i64::try_from(position).ok()
            || required_text(row, 1).ok().as_deref() != Some(*expected_name)
            || required_text(row, 2).ok().as_deref() != Some(*expected_type)
            || required_i64(row, 3).ok() != Some(*expected_not_null)
            || !matches!(row.get(4), Some(Value::Null))
            || required_i64(row, 5).ok() != Some(*expected_pk)
            || required_i64(row, 6).ok() != Some(0)
        {
            return Err(compatibility());
        }
    }
    if !driver::query(
        connection,
        &UnreportedSql::new(format!("PRAGMA index_list('{escaped}')")),
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?
    .is_empty()
        || !driver::query(
            connection,
            &UnreportedSql::new(format!("PRAGMA foreign_key_list('{escaped}')")),
            Vec::new(),
        )
        .map_err(TursoStorageError::initialization)?
        .is_empty()
    {
        return Err(compatibility());
    }
    Ok(())
}

fn validate_table_columns(
    connection: &Db,
    table: &str,
    expected: &[ColumnSpec],
) -> Result<(), TursoStorageError> {
    let sql = UnreportedSql::new(format!("PRAGMA table_xinfo('{table}')"));
    let rows =
        driver::query(connection, &sql, Vec::new()).map_err(TursoStorageError::initialization)?;
    if rows.len() != expected.len() {
        return Err(compatibility());
    }
    for (position, (row, expected)) in rows.iter().zip(expected).enumerate() {
        if row.len() != 7
            || required_i64(row, 0).ok() != i64::try_from(position).ok()
            || required_text(row, 1).ok().as_deref() != Some(expected.name)
            || required_text(row, 2)
                .ok()
                .is_none_or(|value| value.trim().to_ascii_uppercase() != expected.declared_type)
            || required_i64(row, 3).ok() != Some(i64::from(expected.not_null))
            || !default_matches(row.get(4), expected.default_zero)
            || required_i64(row, 5).ok() != Some(expected.primary_key_position)
            || required_i64(row, 6).ok() != Some(0)
        {
            return Err(compatibility());
        }
    }
    Ok(())
}

fn default_matches(value: Option<&Value>, expected_zero: bool) -> bool {
    match (value, expected_zero) {
        (Some(Value::Null), false) => true,
        (Some(Value::Text(value)), true) => {
            value.as_str().chars().all(|character| {
                character == '0'
                    || character == '('
                    || character == ')'
                    || character.is_whitespace()
            }) && value.as_str().contains('0')
        }
        (Some(Value::Numeric(Numeric::Integer(0))), true) => true,
        _ => false,
    }
}

fn validate_search_indexes(connection: &Db) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        "PRAGMA index_list('search_documents')",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    if rows.len() != 2 {
        return Err(compatibility());
    }
    let browse = rows
        .iter()
        .find(|row| required_text(row, 1).ok().as_deref() == Some("search_documents_browse_idx"))
        .ok_or_else(compatibility)?;
    if browse.len() != 5
        || required_i64(browse, 2).ok() != Some(0)
        || required_text(browse, 3).ok().as_deref() != Some("c")
        || required_i64(browse, 4).ok() != Some(0)
    {
        return Err(compatibility());
    }
    let primary = rows
        .iter()
        .find(|row| required_text(row, 3).ok().as_deref() == Some("pk"))
        .ok_or_else(compatibility)?;
    if primary.len() != 5
        || required_i64(primary, 2).ok() != Some(1)
        || required_i64(primary, 4).ok() != Some(0)
    {
        return Err(compatibility());
    }

    let index_rows = driver::query(
        connection,
        "PRAGMA index_xinfo('search_documents_browse_idx')",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let expected = [
        (0, "profile", 0, 1),
        (3, "bucket", 0, 1),
        (5, "timestamp_ms", 1, 1),
        (1, "__typename", 0, 1),
        (2, "id", 0, 1),
        (4, "search_text", 0, 1),
        (6, "source_hash", 0, 1),
    ];
    if index_rows.len() != expected.len() + 1 {
        return Err(compatibility());
    }
    for (sequence, (row, (column, name, descending, key))) in
        index_rows.iter().zip(expected).enumerate()
    {
        if row.len() != 6
            || required_i64(row, 0).ok() != i64::try_from(sequence).ok()
            || required_i64(row, 1).ok() != Some(column)
            || required_text(row, 2).ok().as_deref() != Some(name)
            || required_i64(row, 3).ok() != Some(descending)
            || required_text(row, 4).ok().as_deref() != Some("BINARY")
            || required_i64(row, 5).ok() != Some(key)
        {
            return Err(compatibility());
        }
    }
    let rowid = index_rows.last().ok_or_else(compatibility)?;
    if rowid.len() != 6
        || required_i64(rowid, 0).ok() != Some(expected.len() as i64)
        || required_i64(rowid, 1).ok() != Some(-1)
        || required_i64(rowid, 3).ok() != Some(0)
        || required_text(rowid, 4).ok().as_deref() != Some("BINARY")
        || required_i64(rowid, 5).ok() != Some(0)
    {
        return Err(compatibility());
    }
    Ok(())
}

fn validate_mutation_queue_indexes(connection: &Db) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        "PRAGMA index_list('mutation_queue')",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    if rows.len() != 2 {
        return Err(compatibility());
    }
    let created = rows
        .iter()
        .find(|row| {
            required_text(row, 1).ok().as_deref() == Some("mutation_queue_created_at_ms_idx")
        })
        .ok_or_else(compatibility)?;
    let current = rows
        .iter()
        .find(|row| {
            required_text(row, 1).ok().as_deref() == Some("mutation_queue_current_uuid_idx")
        })
        .ok_or_else(compatibility)?;
    if created.len() != 5
        || required_i64(created, 2).ok() != Some(0)
        || required_text(created, 3).ok().as_deref() != Some("c")
        || required_i64(created, 4).ok() != Some(0)
        || current.len() != 5
        || required_i64(current, 2).ok() != Some(1)
        || required_text(current, 3).ok().as_deref() != Some("c")
        || required_i64(current, 4).ok() != Some(1)
    {
        return Err(compatibility());
    }
    validate_mutation_index_columns(
        connection,
        "mutation_queue_created_at_ms_idx",
        13,
        "created_at_ms",
    )?;
    validate_mutation_index_columns(connection, "mutation_queue_current_uuid_idx", 1, "uuid")?;
    let sql = driver::query(
        connection,
        "SELECT sql FROM sqlite_schema WHERE type = 'index' AND name = 'mutation_queue_current_uuid_idx'",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let [row] = sql.as_slice() else {
        return Err(compatibility());
    };
    let normalized = required_text(row, 0)
        .map_err(|_| compatibility())?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    if normalized
        != "create unique index mutation_queue_current_uuid_idx on mutation_queue (uuid) where superseded = 0"
    {
        return Err(compatibility());
    }
    Ok(())
}

fn validate_mutation_index_columns(
    connection: &Db,
    index: &str,
    column: i64,
    name: &str,
) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        &UnreportedSql::new(format!("PRAGMA index_xinfo('{index}')")),
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let [key, rowid] = rows.as_slice() else {
        return Err(compatibility());
    };
    if key.len() != 6
        || required_i64(key, 0).ok() != Some(0)
        || required_i64(key, 1).ok() != Some(column)
        || required_text(key, 2).ok().as_deref() != Some(name)
        || required_i64(key, 3).ok() != Some(0)
        || required_text(key, 4).ok().as_deref() != Some("BINARY")
        || required_i64(key, 5).ok() != Some(1)
        || rowid.len() != 6
        || required_i64(rowid, 0).ok() != Some(1)
        || required_i64(rowid, 1).ok() != Some(-1)
        || required_i64(rowid, 3).ok() != Some(0)
        || required_text(rowid, 4).ok().as_deref() != Some("BINARY")
        || required_i64(rowid, 5).ok() != Some(0)
    {
        return Err(compatibility());
    }
    Ok(())
}

/// Visits every stored record of one typename in bounded batches.
fn for_each_record(
    connection: &Db,
    typename: &str,
    mut visit: impl FnMut(&EntityKey<'static>, &Record) -> Result<(), TursoStorageError>,
) -> Result<(), TursoStorageError> {
    let mut last_id: Option<String> = None;
    loop {
        let (sql, parameters) = match last_id.as_ref() {
            Some(id) => (
                SEARCH_REBUILD_RECORDS_AFTER,
                vec![
                    text(typename),
                    text(id),
                    Value::from_i64(SEARCH_REBUILD_BATCH_SIZE),
                ],
            ),
            None => (
                SEARCH_REBUILD_RECORDS,
                vec![text(typename), Value::from_i64(SEARCH_REBUILD_BATCH_SIZE)],
            ),
        };
        let rows = driver::query(connection, sql, parameters)?;
        if rows.is_empty() {
            return Ok(());
        }
        for row in rows {
            let key = RecordKey {
                typename: typename.to_owned(),
                id: required_text(&row, 0)?,
            };
            let record = decode_record(&required_blob(&row, 1)?)
                .map_err(|_| TursoStorageError::reset(PhysicalResetReason::Codec))?;
            last_id = Some(key.id.clone());
            visit(&key.into_entity()?, &record)?;
        }
    }
}

/// Validates that `table` has its primary-key index plus exactly the named
/// secondary indexes, each over the expected columns in order.
fn validate_named_indexes(
    connection: &Db,
    table: &'static str,
    expected: &[(&'static str, &[&str])],
) -> Result<(), TursoStorageError> {
    let indexes = driver::query(
        connection,
        &crate::sql!("PRAGMA index_list('{table}')", table),
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    if indexes.len() != expected.len() + 1
        || !indexes.iter().any(|row| {
            row.len() == 5
                && required_i64(row, 2).ok() == Some(1)
                && required_text(row, 3).ok().as_deref() == Some("pk")
        })
    {
        return Err(compatibility());
    }
    for (index, expected_columns) in expected {
        let Some(row) = indexes
            .iter()
            .find(|row| required_text(row, 1).ok().as_deref() == Some(*index))
        else {
            return Err(compatibility());
        };
        if row.len() != 5
            || required_i64(row, 2).ok() != Some(0)
            || required_text(row, 3).ok().as_deref() != Some("c")
        {
            return Err(compatibility());
        }
        let columns = driver::query(
            connection,
            &crate::sql!("PRAGMA index_info('{index}')", index = *index),
            Vec::new(),
        )
        .map_err(TursoStorageError::initialization)?;
        if columns.len() != expected_columns.len()
            || columns.iter().zip(*expected_columns).enumerate().any(
                |(position, (row, expected))| {
                    row.len() != 3
                        || required_i64(row, 0).ok() != i64::try_from(position).ok()
                        || required_text(row, 2).ok().as_deref() != Some(*expected)
                },
            )
        {
            return Err(compatibility());
        }
    }
    Ok(())
}

fn validate_table_indexes(
    connection: &Db,
    table: &str,
    expected_key_columns: &[(i64, &str)],
) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        &UnreportedSql::new(format!(
            "PRAGMA index_list('{}')",
            table.replace('\'', "''")
        )),
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let expected_index_count = usize::from(!expected_key_columns.is_empty());
    if rows.len() != expected_index_count {
        return Err(compatibility());
    }
    let Some(row) = rows.first() else {
        return Ok(());
    };
    if required_i64(row, 0).ok() != Some(0) {
        return Err(compatibility());
    }
    validate_primary_index(connection, row, expected_key_columns)
}

fn validate_primary_index(
    connection: &Db,
    row: &[Value],
    expected_key_columns: &[(i64, &str)],
) -> Result<(), TursoStorageError> {
    if row.len() != 5
        || required_i64(row, 2).ok() != Some(1)
        || required_text(row, 3).ok().as_deref() != Some("pk")
        || required_i64(row, 4).ok() != Some(0)
    {
        return Err(compatibility());
    }
    let index_name = required_text(row, 1).map_err(|_| compatibility())?;
    let index_rows = driver::query(
        connection,
        &UnreportedSql::new(format!(
            "PRAGMA index_xinfo('{}')",
            index_name.replace('\'', "''")
        )),
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    if index_rows.len() != expected_key_columns.len() + 1 {
        return Err(compatibility());
    }
    for (sequence, (row, (expected_column_id, expected_name))) in
        index_rows.iter().zip(expected_key_columns).enumerate()
    {
        if row.len() != 6
            || required_i64(row, 0).ok() != i64::try_from(sequence).ok()
            || required_i64(row, 1).ok() != Some(*expected_column_id)
            || required_text(row, 2).ok().as_deref() != Some(*expected_name)
            || required_i64(row, 3).ok() != Some(0)
            || required_text(row, 4).ok().as_deref() != Some("BINARY")
            || required_i64(row, 5).ok() != Some(1)
        {
            return Err(compatibility());
        }
    }
    let Some(rowid) = index_rows.last() else {
        return Err(compatibility());
    };
    if rowid.len() != 6
        || required_i64(rowid, 0).ok() != i64::try_from(expected_key_columns.len()).ok()
        || required_i64(rowid, 1).ok() != Some(-1)
        || !rowid.get(2).is_some_and(|value| {
            matches!(value, Value::Null)
                || matches!(value, Value::Text(text) if text.as_str().is_empty())
        })
        || required_i64(rowid, 3).ok() != Some(0)
        || required_text(rowid, 4).ok().as_deref() != Some("BINARY")
        || required_i64(rowid, 5).ok() != Some(0)
    {
        return Err(compatibility());
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum SchemaToken {
    Word(String),
    QuotedIdentifier,
    StringLiteral,
    Symbol,
}

impl SchemaToken {
    fn is_keyword(&self, expected: &str) -> bool {
        matches!(self, Self::Word(word) if word == expected)
    }
}

fn validate_table_constraints(
    connection: &Db,
    table: &str,
    expects_autoincrement: bool,
) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        "SELECT sql FROM sqlite_schema WHERE type = 'table' AND name = ?1",
        vec![text(table)],
    )
    .map_err(TursoStorageError::initialization)?;
    let [row] = rows.as_slice() else {
        return Err(compatibility());
    };
    if row.len() != 1 {
        return Err(compatibility());
    }
    let sql = required_text(row, 0).map_err(|_| compatibility())?;
    let tokens = lex_schema(&sql)?;
    if has_forbidden_table_syntax(&tokens) {
        return Err(compatibility());
    }
    let autoincrement_count = tokens
        .iter()
        .filter(|token| token.is_keyword("autoincrement"))
        .count();
    if !expects_autoincrement {
        return (autoincrement_count == 0)
            .then_some(())
            .ok_or_else(compatibility);
    }
    let declaration_count = tokens
        .windows(4)
        .filter(|window| {
            window[0].is_keyword("integer")
                && window[1].is_keyword("primary")
                && window[2].is_keyword("key")
                && window[3].is_keyword("autoincrement")
        })
        .count();
    if autoincrement_count == 1 && declaration_count == 1 {
        Ok(())
    } else {
        Err(compatibility())
    }
}

fn has_forbidden_table_syntax(tokens: &[SchemaToken]) -> bool {
    ["as", "check", "collate", "generated", "unique"]
        .into_iter()
        .any(|keyword| tokens.iter().any(|token| token.is_keyword(keyword)))
}

fn lex_schema(sql: &str) -> Result<Vec<SchemaToken>, TursoStorageError> {
    let characters = sql.chars().collect::<Vec<_>>();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        if character.is_whitespace() {
            index += 1;
            continue;
        }
        if character == '-' && characters.get(index + 1) == Some(&'-') {
            index += 2;
            while index < characters.len() && !matches!(characters[index], '\n' | '\r') {
                index += 1;
            }
            continue;
        }
        if character == '/' && characters.get(index + 1) == Some(&'*') {
            index += 2;
            let mut closed = false;
            while index + 1 < characters.len() {
                if characters[index] == '*' && characters[index + 1] == '/' {
                    index += 2;
                    closed = true;
                    break;
                }
                index += 1;
            }
            if !closed {
                return Err(compatibility());
            }
            continue;
        }
        if character == '\'' {
            index = scan_quoted(&characters, index + 1, '\'')?;
            tokens.push(SchemaToken::StringLiteral);
            continue;
        }
        if matches!(character, '"' | '`') {
            index = scan_quoted(&characters, index + 1, character)?;
            tokens.push(SchemaToken::QuotedIdentifier);
            continue;
        }
        if character == '[' {
            index += 1;
            while index < characters.len() && characters[index] != ']' {
                index += 1;
            }
            if index == characters.len() {
                return Err(compatibility());
            }
            index += 1;
            tokens.push(SchemaToken::QuotedIdentifier);
            continue;
        }
        if character.is_alphabetic() || character == '_' {
            let start = index;
            index += 1;
            while index < characters.len()
                && (characters[index].is_alphanumeric() || matches!(characters[index], '_' | '$'))
            {
                index += 1;
            }
            tokens.push(SchemaToken::Word(
                characters[start..index]
                    .iter()
                    .collect::<String>()
                    .to_lowercase(),
            ));
            continue;
        }
        tokens.push(SchemaToken::Symbol);
        index += 1;
    }
    Ok(tokens)
}

fn scan_quoted(
    characters: &[char],
    mut index: usize,
    delimiter: char,
) -> Result<usize, TursoStorageError> {
    while index < characters.len() {
        if characters[index] == delimiter {
            if characters.get(index + 1) == Some(&delimiter) {
                index += 2;
                continue;
            }
            return Ok(index + 1);
        }
        index += 1;
    }
    Err(compatibility())
}

fn validate_predicate_indexes(connection: &Db) -> Result<(), TursoStorageError> {
    for (table, index, expected_columns) in [
        (
            "index_documents",
            "index_documents_scope_idx",
            &["profile", "partition", "state", "id"][..],
        ),
        (
            "exact_facts",
            "exact_facts_lookup_idx",
            &["attribute", "value", "document_id"][..],
        ),
        (
            "integer_facts",
            "integer_facts_lookup_idx",
            &["attribute", "value", "document_id"][..],
        ),
        (
            "sort_facts",
            "sort_facts_lookup_idx",
            &["attribute", "value", "document_id"][..],
        ),
        (
            "optimistic_exact_facts",
            "optimistic_exact_facts_lookup_idx",
            &["attribute", "value", "document_id"][..],
        ),
        (
            "optimistic_integer_facts",
            "optimistic_integer_facts_lookup_idx",
            &["attribute", "value", "document_id"][..],
        ),
        (
            "optimistic_sort_facts",
            "optimistic_sort_facts_lookup_idx",
            &["attribute", "value", "document_id"][..],
        ),
    ] {
        let indexes = driver::query(
            connection,
            &crate::sql!("PRAGMA index_list('{table}')", table),
            Vec::new(),
        )
        .map_err(TursoStorageError::initialization)?;
        if indexes.len() != 2
            || !indexes
                .iter()
                .any(|row| required_text(row, 1).ok().as_deref() == Some(index))
        {
            return Err(compatibility());
        }
        let columns = driver::query(
            connection,
            &crate::sql!("PRAGMA index_info('{index}')", index),
            Vec::new(),
        )
        .map_err(TursoStorageError::initialization)?;
        if columns.len() != expected_columns.len()
            || columns.iter().zip(expected_columns).enumerate().any(
                |(position, (row, expected))| {
                    row.len() != 3
                        || required_i64(row, 0).ok() != i64::try_from(position).ok()
                        || required_text(row, 2).ok().as_deref() != Some(*expected)
                },
            )
        {
            return Err(compatibility());
        }
    }
    Ok(())
}

fn validate_optimistic_predicate_indexes(connection: &Db) -> Result<(), TursoStorageError> {
    let indexes = driver::query(
        connection,
        "PRAGMA index_list('optimistic_index_documents')",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let expected = [
        (
            "optimistic_index_documents_record_key_idx",
            true,
            &["record_key"][..],
        ),
        (
            "optimistic_index_documents_owner_idx",
            false,
            &["owner_mutation_id", "id"][..],
        ),
        (
            "optimistic_index_documents_scope_idx",
            false,
            &["profile", "partition", "state", "id"][..],
        ),
    ];
    if indexes.len() != expected.len() {
        return Err(compatibility());
    }
    for (index, unique, expected_columns) in expected {
        let Some(row) = indexes
            .iter()
            .find(|row| required_text(row, 1).ok().as_deref() == Some(index))
        else {
            return Err(compatibility());
        };
        if row.len() != 5
            || required_i64(row, 2).ok() != Some(i64::from(unique))
            || required_text(row, 3).ok().as_deref() != Some("c")
        {
            return Err(compatibility());
        }
        let columns = driver::query(
            connection,
            &crate::sql!("PRAGMA index_info('{index}')", index),
            Vec::new(),
        )
        .map_err(TursoStorageError::initialization)?;
        if columns.len() != expected_columns.len()
            || columns.iter().zip(expected_columns).enumerate().any(
                |(position, (row, expected))| {
                    row.len() != 3
                        || required_i64(row, 0).ok() != i64::try_from(position).ok()
                        || required_text(row, 2).ok().as_deref() != Some(*expected)
                },
            )
        {
            return Err(compatibility());
        }
    }
    Ok(())
}

fn validate_no_foreign_keys(connection: &Db, table: &str) -> Result<(), TursoStorageError> {
    let escaped = table.replace('\'', "''");
    if driver::query(
        connection,
        &UnreportedSql::new(format!("PRAGMA foreign_key_list('{escaped}')")),
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?
    .is_empty()
    {
        Ok(())
    } else {
        Err(compatibility())
    }
}

fn validate_optimistic_foreign_key(connection: &Db) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        "PRAGMA foreign_key_list('optimistic_layers')",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let [row] = rows.as_slice() else {
        return Err(compatibility());
    };
    if row.len() != 8
        || required_i64(row, 0).ok() != Some(0)
        || required_i64(row, 1).ok() != Some(0)
        || required_text(row, 2).ok().as_deref() != Some("mutation_queue")
        || required_text(row, 3).ok().as_deref() != Some("mutation_id")
        || required_text(row, 4).ok().as_deref() != Some("id")
        || required_text(row, 5).ok().as_deref() != Some("NO ACTION")
        || required_text(row, 6).ok().as_deref() != Some("CASCADE")
        || required_text(row, 7).ok().as_deref() != Some("NONE")
    {
        return Err(compatibility());
    }
    Ok(())
}

fn validate_shadow_document_foreign_key(connection: &Db) -> Result<(), TursoStorageError> {
    validate_cascade_foreign_key(
        connection,
        "optimistic_index_documents",
        "optimistic_layers",
        "owner_mutation_id",
        "mutation_id",
    )
}

fn validate_fact_foreign_key(
    connection: &Db,
    table: &str,
    parent: &str,
) -> Result<(), TursoStorageError> {
    validate_cascade_foreign_key(connection, table, parent, "document_id", "id")
}

fn validate_cascade_foreign_key(
    connection: &Db,
    table: &str,
    parent: &str,
    from: &str,
    to: &str,
) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        &UnreportedSql::new(format!(
            "PRAGMA foreign_key_list('{}')",
            table.replace('\'', "''")
        )),
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let [row] = rows.as_slice() else {
        return Err(compatibility());
    };
    if row.len() != 8
        || required_i64(row, 0).ok() != Some(0)
        || required_i64(row, 1).ok() != Some(0)
        || required_text(row, 2).ok().as_deref() != Some(parent)
        || required_text(row, 3).ok().as_deref() != Some(from)
        || required_text(row, 4).ok().as_deref() != Some(to)
        || required_text(row, 5).ok().as_deref() != Some("NO ACTION")
        || required_text(row, 6).ok().as_deref() != Some("CASCADE")
        || required_text(row, 7).ok().as_deref() != Some("NONE")
    {
        return Err(compatibility());
    }
    Ok(())
}

fn compatibility() -> TursoStorageError {
    TursoStorageError::reset(PhysicalResetReason::Compatibility)
}

fn validate_queue_consistency(connection: &Db) -> Result<(), TursoStorageError> {
    let queue = driver::query(connection, QUEUE_SELECT, Vec::new())
        .map_err(TursoStorageError::initialization)?;
    for row in queue {
        if parse_queue_row(&row)?.optimistic.is_none() {
            return Err(invariant());
        }
    }
    if driver::query(connection, ORPHAN_LAYER_SELECT, Vec::new())
        .map_err(TursoStorageError::initialization)?
        .is_empty()
    {
        Ok(())
    } else {
        Err(invariant())
    }
}

fn validate_optimistic_shadow_consistency(connection: &Db) -> Result<(), TursoStorageError> {
    if !driver::query(connection, "PRAGMA foreign_key_check", Vec::new())
        .map_err(TursoStorageError::initialization)?
        .is_empty()
    {
        return Err(invariant());
    }
    for row in driver::query(
        connection,
        "SELECT state, incomplete_kind FROM optimistic_index_documents",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?
    {
        if row.len() != 2 {
            return Err(invariant());
        }
        let incomplete_kind = nullable_i64(&row, 1)?;
        match OptimisticIndexDocumentState::try_from(required_i64(&row, 0)?)? {
            OptimisticIndexDocumentState::Complete | OptimisticIndexDocumentState::Deleted => {
                if incomplete_kind.is_some() {
                    return Err(invariant());
                }
            }
            OptimisticIndexDocumentState::Incomplete => {
                projection_incomplete_kind(incomplete_kind.ok_or_else(invariant)?)?;
            }
        }
    }
    if !driver::query(
        connection,
        "SELECT 1 FROM optimistic_index_documents AS d WHERE d.state <> 0 AND (EXISTS (SELECT 1 FROM optimistic_exact_facts AS f WHERE f.document_id = d.id) OR EXISTS (SELECT 1 FROM optimistic_integer_facts AS f WHERE f.document_id = d.id) OR EXISTS (SELECT 1 FROM optimistic_sort_facts AS f WHERE f.document_id = d.id)) LIMIT 1",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?
    .is_empty()
    {
        return Err(invariant());
    }
    let rows = driver::query(
        connection,
        "SELECT document_id, attribute FROM optimistic_uncertain_attributes ORDER BY document_id, attribute",
        Vec::new(),
    )
    .map_err(TursoStorageError::initialization)?;
    let mut by_document: HashMap<i64, Vec<String>> = HashMap::new();
    for row in rows {
        by_document
            .entry(required_i64(&row, 0)?)
            .or_default()
            .push(required_text(&row, 1)?);
    }
    for attributes in by_document.into_values() {
        parse_optimistic_uncertainty(attributes)?;
    }
    Ok(())
}

struct EncodedRecord {
    key: RecordKey,
    value: Vec<u8>,
    search_documents: Vec<SearchDocument>,
    calendar_range: Option<cache_core::calendar::CalendarRangeRow>,
    channel_timeline: Option<channel_timeline::Entry>,
    contact: Option<Record>,
}

impl TursoStorage {
    /// Writes the records `prepare` encodes, with projection changes, in one
    /// transaction. Encoding runs once storage is known healthy.
    fn put_encoded_with_projections(
        &mut self,
        prepare: impl FnOnce() -> Result<Vec<EncodedRecord>, TursoStorageError>,
        projections: Vec<ProjectionMutation>,
        channel: Option<&ChannelWrite>,
    ) -> Result<(), TursoStorageError> {
        self.require_healthy()?;
        let result = (|| {
            let mut entries = prepare()?;
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Cache, || {
                if let Some(channel) = channel {
                    channel_timeline::apply(&connection, channel)?;
                }
                self.insert_records(&connection, &mut entries)?;
                write_derived_rows(&connection, &entries)?;
                write_projection_mutations(&connection, projections)
            })
        })();
        self.latch_result(result)
    }

    /// Upserts encoded records inside the caller's write transaction, taking
    /// their values. Their derived rows are the caller's to write.
    fn insert_records(
        &self,
        connection: &Db,
        entries: &mut [EncodedRecord],
    ) -> Result<(), TursoStorageError> {
        // Several records per statement: on a cold write, running one
        // statement per record cost more than the rows it wrote.
        let mut written = 0;
        for size in insert_batches(entries.len()) {
            let mut values = Vec::with_capacity(size * 3);
            for entry in &mut entries[written..written + size] {
                values.extend([
                    text(&entry.key.typename),
                    text(&entry.key.id),
                    Value::from_blob(std::mem::take(&mut entry.value)),
                ]);
            }
            insert_rows(
                connection,
                RECORD_UPSERT_PREFIX,
                RECORD_UPSERT_SUFFIX,
                3,
                values,
            )?;
            for index in written..written + size {
                self.fault_after(TestFaultSite::Put, index)?;
            }
            written += size;
        }
        Ok(())
    }
}

/// Encodes records for storage. An owned batch drops each decoded record once
/// it is encoded.
fn prepare_records<K, R>(
    entries: impl IntoIterator<Item = (K, R)>,
) -> Result<Vec<EncodedRecord>, TursoStorageError>
where
    K: std::borrow::Borrow<EntityKey<'static>>,
    R: std::borrow::Borrow<Record>,
{
    entries
        .into_iter()
        .map(|(key, record)| {
            let (key, record) = (key.borrow(), record.borrow());

            let value = encode_record(record);
            Ok(EncodedRecord {
                key: RecordKey::from_entity(key)?,
                search_documents: project_encoded_search_documents(key, record, &value),
                value,
                calendar_range: cache_core::calendar::project_calendar_range(key, record),
                channel_timeline: channel_timeline::Entry::project(key, record),
                contact: key.as_ref().starts_with("GraphqlContact:").then(|| Record {
                    fields: record
                        .fields
                        .iter()
                        .filter(|(field, _)| {
                            cache_core::people::sql::projection::INPUT_FIELDS
                                .contains(&field.as_str())
                        })
                        .map(|(field, value)| (field.clone(), value.clone()))
                        .collect(),
                }),
            })
        })
        .collect()
}

fn delete_search_document(
    rowid_statement: &mut driver::Prepared,
    delete_statement: &mut driver::Prepared,
    profile: SearchProfile,
    key: &RecordKey,
) -> Result<(), TursoStorageError> {
    let rows = driver::query_prepared(
        rowid_statement,
        vec![text(profile.as_str()), text(&key.typename), text(&key.id)],
    )?;
    match rows.as_slice() {
        [] => Ok(()),
        [row] => require_changed(
            driver::execute_prepared(
                delete_statement,
                vec![Value::from_i64(required_i64(row, 0)?)],
            )?,
            1,
        ),
        _ => Err(invariant()),
    }
}

fn delete_search_documents_batch(
    connection: &Db,
    profile: SearchProfile,
    keys: &[&RecordKey],
) -> Result<(), TursoStorageError> {
    for keys in keys.chunks(SEARCH_WRITE_BATCH_SIZE) {
        let lookup_sql = Sql::repeat(SEARCH_ROWID, keys.len(), " UNION ALL ");
        let mut parameters = Vec::with_capacity(keys.len() * 3);
        for key in keys {
            parameters.push(text(profile.as_str()));
            parameters.push(text(&key.typename));
            parameters.push(text(&key.id));
        }
        let rowids = driver::query(connection, &lookup_sql, parameters)?
            .iter()
            .map(|row| required_i64(row, 0))
            .collect::<Result<BTreeSet<_>, _>>()?;
        if rowids.is_empty() {
            continue;
        }
        let expected = i64::try_from(rowids.len()).map_err(|_| invariant())?;
        require_changed(
            driver::execute(
                connection,
                &crate::sql!(
                    "DELETE FROM search_documents WHERE rowid IN ({placeholders})",
                    placeholders = sql_placeholders(rowids.len())
                ),
                rowids.into_iter().map(Value::from_i64).collect(),
            )?,
            expected,
        )?;
    }
    Ok(())
}

fn upsert_search_documents_batch(
    connection: &Db,
    documents: &[(&RecordKey, &SearchDocument)],
) -> Result<(), TursoStorageError> {
    for documents in documents.chunks(SEARCH_WRITE_BATCH_SIZE) {
        let values_sql = Sql::repeat(SEARCH_UPSERT_ROW, documents.len(), ", ");
        let mut parameters = Vec::with_capacity(documents.len() * 7);
        for (key, document) in documents {
            parameters.push(text(document.profile.as_str()));
            parameters.push(text(&key.typename));
            parameters.push(text(&key.id));
            parameters.push(text(&document.bucket));
            parameters.push(text(&document.search_text));
            parameters.push(Value::from_i64(document.timestamp_ms));
            parameters.push(text(&document.source_hash));
        }
        require_changed(
            driver::execute(
                connection,
                &crate::sql!(
                    "{prefix}{values_sql}{suffix}",
                    prefix = SEARCH_UPSERT_PREFIX,
                    values_sql,
                    suffix = SEARCH_UPSERT_SUFFIX
                ),
                parameters,
            )?,
            i64::try_from(documents.len()).map_err(|_| invariant())?,
        )?;
    }
    Ok(())
}

/// Writes every derived row of upserted records in the records' transaction.
fn write_derived_rows(connection: &Db, entries: &[EncodedRecord]) -> Result<(), TursoStorageError> {
    write_search_documents(connection, entries)?;
    calendar::write_ranges(connection, entries)?;
    channel_timeline::write_rows(connection, entries)?;
    people_sql::write(connection, entries)
}

fn write_search_documents(
    connection: &Db,
    entries: &[EncodedRecord],
) -> Result<(), TursoStorageError> {
    let mut last_entry_by_key = HashMap::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        last_entry_by_key.insert((entry.key.typename.as_str(), entry.key.id.as_str()), index);
    }
    let entries = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            (last_entry_by_key.get(&(entry.key.typename.as_str(), entry.key.id.as_str()))
                == Some(&index))
            .then_some(entry)
        })
        .collect::<Vec<_>>();
    let stale_keys = entries
        .iter()
        .filter(|entry| {
            !entry
                .search_documents
                .iter()
                .any(|document| document.profile == SearchProfile::QuickAccessV1)
        })
        .map(|entry| &entry.key)
        .collect::<Vec<_>>();
    delete_search_documents_batch(connection, SearchProfile::QuickAccessV1, &stale_keys)?;

    let documents = entries
        .iter()
        .flat_map(|entry| {
            entry
                .search_documents
                .iter()
                .map(|document| (&entry.key, document))
        })
        .collect::<Vec<_>>();
    upsert_search_documents_batch(connection, &documents)
}

fn parse_search_document(
    row: &[Value],
    profile: SearchProfile,
) -> Result<SearchDocument, TursoStorageError> {
    if row.len() != 6 {
        return Err(invariant());
    }
    let key = RecordKey {
        typename: required_text(row, 0)?,
        id: required_text(row, 1)?,
    }
    .into_entity()?;
    Ok(SearchDocument {
        profile,
        record_key: key,
        bucket: required_text(row, 2)?,
        search_text: required_text(row, 3)?,
        timestamp_ms: required_i64(row, 4)?,
        source_hash: required_text(row, 5)?,
    })
}

fn mutation_values(entry: &NewQueuedMutation) -> Result<Vec<Value>, TursoStorageError> {
    let mutation = &entry.mutation;
    Ok(vec![
        text(&entry.uuid.to_string()),
        text(&mutation.request.query),
        optional_text(mutation.request.operation_name.as_deref()),
        text(&mutation.request.variables_json),
        optional_text(mutation.request.identity.as_deref()),
        Value::from_i64(i64::from(mutation.attempt_count)),
        optional_i64(mutation.next_attempt_at_ms),
        optional_text(mutation.lease_owner.as_deref()),
        Value::from_i64(generation_to_sql(mutation.lease_generation)?),
        optional_i64(mutation.lease_expires_at_ms),
        optional_text(mutation.last_error.as_deref()),
        Value::from_i64(mutation.created_at_ms),
    ])
}

struct ParsedQueueRow {
    id: MutationId,
    uuid: uuid::Uuid,
    superseded: bool,
    mutation: StoredMutation,
    optimistic: Option<PersistedOptimisticLayer>,
}

fn parse_queue_row(row: &[Value]) -> Result<ParsedQueueRow, TursoStorageError> {
    if row.len() != 17 {
        return Err(invariant());
    }
    let optimistic = match (&row[14], &row[15]) {
        (Value::Null, Value::Null) => None,
        (Value::Null, _) | (_, Value::Null) => return Err(invariant()),
        _ => Some(PersistedOptimisticLayer {
            optimistic_data_json: required_text(row, 14)?,
            normalized_updates: decode_record_updates(&required_blob(row, 15)?)
                .map_err(|_| TursoStorageError::reset(PhysicalResetReason::Codec))?,
        }),
    };
    Ok(ParsedQueueRow {
        id: mutation_id_from_row(required_i64(row, 0)?)?,
        uuid: parse_uuid(&required_text(row, 1)?)?,
        superseded: parse_boolean(row, 2)?,
        mutation: StoredMutation {
            request: MutationRequest {
                query: required_text(row, 3)?,
                operation_name: nullable_text(row, 4)?,
                variables_json: required_text(row, 5)?,
                identity: nullable_text(row, 6)?,
            },
            attempt_count: u32::try_from(required_i64(row, 7)?).map_err(|_| invariant())?,
            server_failure_count: mutation_retry::parse(nullable_text(row, 16)?)?,
            next_attempt_at_ms: nullable_i64(row, 8)?,
            lease_owner: nullable_text(row, 9)?,
            lease_generation: u64::try_from(required_i64(row, 10)?).map_err(|_| invariant())?,
            lease_expires_at_ms: nullable_i64(row, 11)?,
            last_error: nullable_text(row, 12)?,
            created_at_ms: required_i64(row, 13)?,
        },
        optimistic,
    })
}

fn parse_uuid(value: &str) -> Result<uuid::Uuid, TursoStorageError> {
    uuid::Uuid::parse_str(value).map_err(|_| invariant())
}

fn parse_boolean(row: &[Value], index: usize) -> Result<bool, TursoStorageError> {
    match required_i64(row, index)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(invariant()),
    }
}

fn claim_is_current(
    connection: &Db,
    id: i64,
    claim: &MutationClaimToken,
) -> Result<bool, TursoStorageError> {
    let rows = driver::query(connection, CLAIM_SELECT, vec![Value::from_i64(id)])?;
    match rows.as_slice() {
        [] => Ok(false),
        [row] => Ok(
            nullable_text(row, 0)?.as_deref() == Some(claim.owner.as_str())
                && u64::try_from(required_i64(row, 1)?).map_err(|_| invariant())?
                    == claim.generation,
        ),
        _ => Err(invariant()),
    }
}

fn require_layer(connection: &Db, id: i64) -> Result<(), TursoStorageError> {
    let rows = driver::query(connection, REQUIRE_LAYER_SELECT, vec![Value::from_i64(id)])?;
    if rows.len() == 1 && required_i64(&rows[0], 0)? == 1 {
        Ok(())
    } else {
        Err(invariant())
    }
}

fn mutation_id_from_row(value: i64) -> Result<MutationId, TursoStorageError> {
    if value <= 0 {
        Err(invariant())
    } else {
        u64::try_from(value).map_err(|_| invariant())
    }
}

fn mutation_id_to_sql(value: MutationId) -> Result<i64, TursoStorageError> {
    let value = i64::try_from(value).map_err(|_| TursoStorageError::InvalidInput)?;
    if value > 0 {
        Ok(value)
    } else {
        Err(TursoStorageError::InvalidInput)
    }
}

fn generation_to_sql(value: u64) -> Result<i64, TursoStorageError> {
    i64::try_from(value).map_err(|_| TursoStorageError::InvalidInput)
}

fn text(value: &str) -> Value {
    Value::from_text(value.to_owned())
}

/// SQL string literal for statements that accept no bound parameters
/// (`VACUUM INTO <path>`).
#[cfg(not(target_arch = "wasm32"))]
fn sql_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn optional_text(value: Option<&str>) -> Value {
    value.map_or(Value::Null, text)
}

fn optional_i64(value: Option<i64>) -> Value {
    value.map_or(Value::Null, Value::from_i64)
}

fn required_value(row: &[Value], index: usize) -> Result<&Value, TursoStorageError> {
    row.get(index)
        .ok_or_else(|| TursoStorageError::reset(PhysicalResetReason::Corruption))
}

fn required_text(row: &[Value], index: usize) -> Result<String, TursoStorageError> {
    match required_value(row, index)? {
        Value::Text(value) => Ok(value.as_str().to_owned()),
        _ => Err(TursoStorageError::reset(PhysicalResetReason::Corruption)),
    }
}

fn nullable_text(row: &[Value], index: usize) -> Result<Option<String>, TursoStorageError> {
    match required_value(row, index)? {
        Value::Null => Ok(None),
        Value::Text(value) => Ok(Some(value.as_str().to_owned())),
        _ => Err(TursoStorageError::reset(PhysicalResetReason::Corruption)),
    }
}

fn required_blob(row: &[Value], index: usize) -> Result<Vec<u8>, TursoStorageError> {
    match required_value(row, index)? {
        Value::Blob(value) => Ok(value.to_vec()),
        _ => Err(TursoStorageError::reset(PhysicalResetReason::Corruption)),
    }
}

fn required_i64(row: &[Value], index: usize) -> Result<i64, TursoStorageError> {
    match required_value(row, index)? {
        Value::Numeric(Numeric::Integer(value)) => Ok(*value),
        _ => Err(TursoStorageError::reset(PhysicalResetReason::Corruption)),
    }
}

fn nullable_i64(row: &[Value], index: usize) -> Result<Option<i64>, TursoStorageError> {
    match required_value(row, index)? {
        Value::Null => Ok(None),
        Value::Numeric(Numeric::Integer(value)) => Ok(Some(*value)),
        _ => Err(TursoStorageError::reset(PhysicalResetReason::Corruption)),
    }
}

fn require_changed(changed: i64, expected: i64) -> Result<(), TursoStorageError> {
    if changed == expected {
        Ok(())
    } else {
        Err(invariant())
    }
}

fn changed_to_bool(changed: i64) -> Result<bool, TursoStorageError> {
    match changed {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(invariant()),
    }
}

fn invariant() -> TursoStorageError {
    TursoStorageError::reset(PhysicalResetReason::Invariant)
}

#[derive(Clone, Copy)]
enum TestFaultSite {
    Diagnostics,
    Put,
    Delete,
    Enqueue,
    /// The claim an upsert makes in its own transaction.
    Claim,
    Complete,
    Discard,
    Clear,
}

impl TursoStorage {
    fn fault_after(&self, site: TestFaultSite, index: usize) -> Result<(), TursoStorageError> {
        #[cfg(all(test, not(target_arch = "wasm32")))]
        {
            let mut fault = self.fault.lock().unwrap_or_else(|error| error.into_inner());
            if let Some((fault_state, fault_code)) = fault
                .as_ref()
                .and_then(|fault| fault.rollback_io_step_at(site, index))
            {
                fault_state.store(fault_code, Ordering::SeqCst);
                *fault = None;
                // This pinned Turso rollback emits no File completion after
                // this operation failure. Force its IO::step polling boundary
                // instead; no successful or unrelated completion is repurposed.
                driver::arm_rollback_control_io();
                return Err(TursoStorageError::Database);
            }
            if let Some(error) = fault.as_ref().and_then(|fault| fault.error_at(site, index)) {
                *fault = None;
                return Err(error);
            }
        }
        #[cfg(any(not(test), target_arch = "wasm32"))]
        let _ = (site, index);
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[derive(Clone)]
enum TestFault {
    After {
        site: TestFaultSite,
        index: usize,
    },
    ResetAfter {
        site: TestFaultSite,
        index: usize,
        reason: PhysicalResetReason,
    },
    RollbackIoStepAfter {
        site: TestFaultSite,
        index: usize,
        fault_state: Arc<AtomicU8>,
        fault_code: u8,
    },
}

#[cfg(all(test, not(target_arch = "wasm32")))]
impl TestFault {
    fn error_at(&self, site: TestFaultSite, index: usize) -> Option<TursoStorageError> {
        let (expected_site, expected_index, error) = match self {
            Self::After { site, index } => (site, index, TursoStorageError::Database),
            Self::ResetAfter {
                site,
                index,
                reason,
            } => (site, index, TursoStorageError::reset(*reason)),
            Self::RollbackIoStepAfter { .. } => return None,
        };
        (std::mem::discriminant(expected_site) == std::mem::discriminant(&site)
            && *expected_index == index)
            .then_some(error)
    }

    fn rollback_io_step_at(
        &self,
        site: TestFaultSite,
        index: usize,
    ) -> Option<(Arc<AtomicU8>, u8)> {
        let Self::RollbackIoStepAfter {
            site: expected_site,
            index: expected_index,
            fault_state,
            fault_code,
        } = self
        else {
            return None;
        };
        (std::mem::discriminant(expected_site) == std::mem::discriminant(&site)
            && *expected_index == index)
            .then(|| (fault_state.clone(), *fault_code))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
impl TursoStorage {
    fn arm_fault(&self, fault: TestFault) {
        *self.fault.lock().unwrap_or_else(|error| error.into_inner()) = Some(fault);
    }
}

mod alternatives;
mod bounded_selection;
mod calendar;
mod channel_timeline;
mod conjunction;
mod contact_search;
mod derived_sorts;
mod integrity;
mod mail_attachments;
mod migration;
mod mutation_retry;
mod name_search;
mod page_retention;
mod people_sql;
mod queue_salvage;
mod record_batch;
mod schema_store;
mod search;
mod sync;

#[cfg(all(test, target_arch = "wasm32"))]
mod browser_test;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod test;
