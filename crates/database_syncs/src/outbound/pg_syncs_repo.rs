//! Syncs in Postgres: `database_syncs`, and the rows each wrote in
//! `database_sync_rows`.

#[cfg(test)]
mod test;

use std::str::FromStr;

use chrono::{DateTime, Utc};
use import_notion::domain::model::NotionId;
use macro_user_id::user_id::MacroUserIdStr;
use models_databases::{DatabaseId, RowId, TableId};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::models::{
    ClaimedSync, DatabaseSync, FinishedClaim, FinishedRun, NewSyncRecord, SourceClaim, SourceKind,
    SyncFailure, SyncId, SyncScan, SyncSource, SyncStatus,
};
use crate::domain::plan::{Fingerprint, RowMapping};
use crate::domain::ports::DatabaseSyncsRepo;
use crate::domain::source::table_id;
use crate::trace_context;

/// A sync's status from its stored outcome columns.
fn stored_status(
    failure: Option<SyncFailure>,
    last_synced_at: Option<DateTime<Utc>>,
    last_skipped_rows: i32,
    last_read_complete: bool,
) -> Result<SyncStatus, rootcause::Report> {
    let skipped_rows = u32::try_from(last_skipped_rows)
        .map_err(|_| rootcause::report!("stored skipped rows are negative"))?;
    Ok(match (failure, last_synced_at) {
        (Some(failure), _) => SyncStatus::Failed { failure },
        (None, Some(_)) if skipped_rows == 0 && last_read_complete => SyncStatus::Synced,
        (None, Some(_)) => SyncStatus::Partial {
            skipped_rows,
            read_complete: last_read_complete,
        },
        (None, None) => SyncStatus::Pending,
    })
}

/// [`DatabaseSyncsRepo`] over MacroDB.
#[derive(Debug, Clone)]
pub struct PgSyncsRepo {
    pool: PgPool,
}

impl PgSyncsRepo {
    /// Syncs kept in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// `source_config` of a Notion sync.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NotionConfig {
    data_source_id: NotionId,
}

/// `source_config` of a Granola sync: the creator's meetings, nothing more.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GranolaConfig {}

fn stored_source(
    source: &SyncSource,
) -> Result<(SourceKind, serde_json::Value), rootcause::Report> {
    let config = match source {
        SyncSource::GranolaMeetings => serde_json::to_value(GranolaConfig {})?,
        SyncSource::NotionDataSource { data_source_id } => serde_json::to_value(NotionConfig {
            data_source_id: data_source_id.clone(),
        })?,
    };
    Ok((source.kind(), config))
}

fn read_source(kind: &str, config: serde_json::Value) -> Result<SyncSource, rootcause::Report> {
    Ok(match SourceKind::from_str(kind)? {
        SourceKind::GranolaMeetings => {
            let GranolaConfig {} = serde_json::from_value(config)?;
            SyncSource::GranolaMeetings
        }
        SourceKind::NotionDataSource => {
            let NotionConfig { data_source_id } = serde_json::from_value(config)?;
            SyncSource::NotionDataSource { data_source_id }
        }
    })
}

struct SyncRow {
    id: Uuid,
    database_id: Uuid,
    table_id: Uuid,
    created_by: String,
    source: String,
    source_config: serde_json::Value,
    columns: serde_json::Value,
    detached_columns: serde_json::Value,
    last_synced_at: Option<DateTime<Utc>>,
    last_failure: Option<String>,
    last_skipped_rows: i32,
    last_read_complete: bool,
    created_at: DateTime<Utc>,
}

impl TryFrom<SyncRow> for DatabaseSync {
    type Error = rootcause::Report;

    fn try_from(row: SyncRow) -> Result<Self, Self::Error> {
        let failure = row
            .last_failure
            .as_deref()
            .map(SyncFailure::from_str)
            .transpose()?;
        let status = stored_status(
            failure,
            row.last_synced_at,
            row.last_skipped_rows,
            row.last_read_complete,
        )?;
        Ok(Self {
            id: row.id,
            database_id: DatabaseId::from_uuid(row.database_id),
            table_id: TableId::from_uuid(row.table_id),
            created_by: MacroUserIdStr::try_from(row.created_by)
                .map_err(|error| rootcause::report!("stored creator is not a user id: {error}"))?,
            source: read_source(&row.source, row.source_config)?,
            columns: serde_json::from_value(row.columns)?,
            detached_columns: serde_json::from_value(row.detached_columns)?,
            status,
            last_synced_at: row.last_synced_at,
            created_at: row.created_at,
        })
    }
}

/// Whether the run holding `lease` still holds the sync, and its lease has
/// not run out, locking the sync's row until `transaction` ends so it is
/// neither deleted nor taken over while the run writes. `FOR KEY SHARE`
/// holds off a delete and a takeover (`FOR UPDATE`), but not the plain
/// updates that mark the sync due, which never wait for a run's write.
async fn lease_held(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    sync_id: SyncId,
    lease: Uuid,
) -> Result<bool, rootcause::Report> {
    let held = sqlx::query_scalar!(
        r#"
        SELECT id FROM database_syncs
        WHERE id = $1 AND lease_id = $2 AND lease_expires_at > now()
        FOR KEY SHARE
        "#,
        sync_id,
        lease,
    )
    .fetch_optional(&mut **transaction)
    .await?;
    Ok(held.is_some())
}

/// Serialize a sync id's claim, finish and delete: each takes this lock
/// first.
async fn lock_sync_id(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    sync_id: SyncId,
) -> Result<(), sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))::text",
        sync_id.to_string(),
    )
    .fetch_one(&mut **transaction)
    .await?;
    Ok(())
}

/// Delete a sync of the database, or end a create's claim under its id,
/// and tombstone the id, under the id's lock; whether there was either. A
/// create still making the claim's table then writes nothing.
async fn unlink(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    database_id: DatabaseId,
    sync_id: SyncId,
) -> Result<bool, rootcause::Report> {
    lock_sync_id(transaction, sync_id).await?;
    let deleted = sqlx::query!(
        r#"
        WITH deleted AS (
            DELETE FROM database_syncs WHERE id = $1 AND database_id = $2 RETURNING id
        ), unclaimed AS (
            DELETE FROM database_sync_claims WHERE sync_id = $1 AND database_id = $2
            RETURNING sync_id
        )
        INSERT INTO database_sync_tombstones (sync_id)
        SELECT id FROM deleted
        UNION
        SELECT sync_id FROM unclaimed
        ON CONFLICT (sync_id) DO NOTHING
        "#,
        sync_id,
        database_id.as_uuid(),
    )
    .execute(&mut **transaction)
    .await?;
    Ok(deleted.rows_affected() > 0)
}

/// How long a claim or finish waits for a lock another create holds on the
/// slot, the id or the claim, before it answers busy. Those hold them only
/// for a few statements, or for one table write.
const CLAIM_LOCK_WAIT: &str = "3s";

/// Whose a database's slot for one source is: a Granola source is its
/// creator's meetings; a Notion data source is one source for every editor.
fn slot_owner<'creator>(
    source: &SyncSource,
    creator: &'creator MacroUserIdStr<'static>,
) -> Option<&'creator str> {
    match source {
        SyncSource::GranolaMeetings => Some(creator.as_ref()),
        SyncSource::NotionDataSource { .. } => None,
    }
}

/// The advisory lock key of a database's slot for one source: a Notion
/// data source by its canonical id, Granola by its creator.
fn slot_key(
    database_id: DatabaseId,
    source: &SyncSource,
    creator: &MacroUserIdStr<'static>,
) -> Result<String, rootcause::Report> {
    let (kind, config) = stored_source(source)?;
    let slot = format!(
        "database_sync_source:{database_id}:{}:{config}",
        kind.as_ref()
    );
    Ok(match slot_owner(source, creator) {
        Some(owner) => format!("{slot}:{owner}"),
        None => format!("{slot}:"),
    })
}

/// Take the transaction-scoped advisory lock of a database's slot for one
/// source. Only short transactions that need no other connection take it,
/// and they wait for it no longer than [`CLAIM_LOCK_WAIT`].
async fn lock_source_slot(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    database_id: DatabaseId,
    source: &SyncSource,
    creator: &MacroUserIdStr<'static>,
) -> Result<(), ClaimError> {
    let slot = slot_key(database_id, source, creator)?;
    sqlx::query_scalar!(
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))::text",
        slot,
    )
    .fetch_one(&mut **transaction)
    .await?;
    Ok(())
}

/// Why a claim or a finish stopped.
#[derive(Debug)]
enum ClaimError {
    /// A lock it waited for stayed held past [`CLAIM_LOCK_WAIT`], or its
    /// wait was chosen to break a deadlock.
    Busy,
    Failed(rootcause::Report),
}

impl From<sqlx::Error> for ClaimError {
    fn from(error: sqlx::Error) -> Self {
        let code = error
            .as_database_error()
            .and_then(|database| database.code().map(|code| code.into_owned()));
        match code.as_deref() {
            // lock_not_available, deadlock_detected
            Some("55P03" | "40P01") => ClaimError::Busy,
            _ => ClaimError::Failed(error.into()),
        }
    }
}

impl From<rootcause::Report> for ClaimError {
    fn from(report: rootcause::Report) -> Self {
        ClaimError::Failed(report)
    }
}

impl From<serde_json::Error> for ClaimError {
    fn from(error: serde_json::Error) -> Self {
        ClaimError::Failed(error.into())
    }
}

/// Whether `error` is a foreign key's refusal.
fn foreign_key_violated(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|database| database.is_foreign_key_violation())
}

/// Begin a claim's or a finish's transaction, its lock waits bounded.
async fn begin_bounded(
    pool: &PgPool,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, ClaimError> {
    let mut transaction = pool.begin().await?;
    sqlx::query_scalar!(
        "SELECT set_config('lock_timeout', $1, true)",
        CLAIM_LOCK_WAIT
    )
    .fetch_one(&mut *transaction)
    .await?;
    Ok(transaction)
}

/// Store a new sync under its id's lock, unless the id is stored or was
/// deleted, with no claim: test fixtures only.
#[cfg(test)]
async fn store_sync(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    sync: NewSyncRecord,
) -> Result<(), rootcause::Report> {
    let (kind, config) = stored_source(&sync.source)?;
    // After the id's lock, so a delete of it has committed its tombstone or
    // not begun: this statement's snapshot sees it either way.
    lock_sync_id(transaction, sync.id).await?;
    sqlx::query!(
        r#"
        INSERT INTO database_syncs
            (id, database_id, table_id, created_by, source, source_config, columns,
                due_traceparent)
        SELECT $1, $2, $3, $4, $5, $6, $7, $8
        WHERE NOT EXISTS (SELECT 1 FROM database_sync_tombstones WHERE sync_id = $1)
        ON CONFLICT DO NOTHING
        "#,
        sync.id,
        sync.database_id.as_uuid(),
        sync.table_id.as_uuid(),
        sync.created_by.as_ref(),
        kind.as_ref(),
        config,
        serde_json::to_value(&sync.columns)?,
        trace_context::current(),
    )
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

/// The database's live sync of `source`; for Granola, `creator`'s.
async fn live_source_sync(
    connection: &mut sqlx::PgConnection,
    database_id: DatabaseId,
    source: &SyncSource,
    creator: &MacroUserIdStr<'static>,
) -> Result<Option<DatabaseSync>, rootcause::Report> {
    let (kind, config) = stored_source(source)?;
    let granola = matches!(source, SyncSource::GranolaMeetings);
    sqlx::query_as!(
        SyncRow,
        r#"
        SELECT id, database_id, table_id, created_by, source, source_config, columns,
            detached_columns, last_synced_at, last_failure, last_skipped_rows,
            last_read_complete, created_at
        FROM database_syncs
        WHERE database_id = $1 AND source = $2 AND source_config = $3
            AND (NOT $4 OR created_by = $5)
        ORDER BY created_at, id
        LIMIT 1
        "#,
        database_id.as_uuid(),
        kind.as_ref(),
        config,
        granola,
        creator.as_ref(),
    )
    .fetch_optional(connection)
    .await?
    .map(DatabaseSync::try_from)
    .transpose()
}

#[cfg(test)]
impl PgSyncsRepo {
    /// Store a sync with no claim, as a fixture.
    pub(crate) async fn insert_sync(&self, sync: NewSyncRecord) -> Result<(), rootcause::Report> {
        let mut transaction = self.pool.begin().await?;
        store_sync(&mut transaction, sync).await?;
        transaction.commit().await?;
        Ok(())
    }
}

/// A claim's outcome, for its span.
fn claim_outcome(claim: &SourceClaim) -> &'static str {
    match claim {
        SourceClaim::Live(_) => "live",
        SourceClaim::Pending(_) => "pending",
        SourceClaim::IdTaken => "id_taken",
        SourceClaim::Busy => "busy",
    }
}

/// A finish's outcome, for its span.
fn finish_outcome(finished: &FinishedClaim) -> &'static str {
    match finished {
        FinishedClaim::Stored(_) => "stored",
        FinishedClaim::Live(_) => "live",
        FinishedClaim::Ended => "ended",
        FinishedClaim::Busy => "busy",
    }
}

impl PgSyncsRepo {
    async fn claim_slot(
        &self,
        database_id: DatabaseId,
        source: &SyncSource,
        creator: &MacroUserIdStr<'static>,
        sync_id: SyncId,
    ) -> Result<SourceClaim, ClaimError> {
        let (kind, config) = stored_source(source)?;
        let owner = slot_owner(source, creator);
        let mut transaction = begin_bounded(&self.pool).await?;
        // Serializes this against other claims and finishes of the slot, so
        // the live sync and the claim are read as one.
        lock_source_slot(&mut transaction, database_id, source, creator).await?;
        if let Some(live) = live_source_sync(&mut transaction, database_id, source, creator).await?
        {
            return Ok(SourceClaim::Live(live));
        }
        let pending = sqlx::query_scalar!(
            r#"
            SELECT sync_id FROM database_sync_claims
            WHERE database_id = $1 AND source = $2 AND source_config = $3
                AND COALESCE(owner, '') = COALESCE($4, '')
            "#,
            database_id.as_uuid(),
            kind.as_ref(),
            config,
            owner,
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if let Some(pending) = pending {
            return Ok(SourceClaim::Pending(pending));
        }
        // Under the id's lock, so a sync stored, deleted or claimed under it
        // has committed or not begun: the id is free only when it is neither
        // live anywhere, nor deleted, nor another slot's claim.
        lock_sync_id(&mut transaction, sync_id).await?;
        let free = sqlx::query_scalar!(
            r#"
            SELECT NOT EXISTS (SELECT 1 FROM database_syncs WHERE id = $1)
                AND NOT EXISTS (SELECT 1 FROM database_sync_tombstones WHERE sync_id = $1)
                AND NOT EXISTS (SELECT 1 FROM database_sync_claims WHERE sync_id = $1)
                AS "free!"
            "#,
            sync_id,
        )
        .fetch_one(&mut *transaction)
        .await?;
        if !free {
            return Ok(SourceClaim::IdTaken);
        }
        let claimed_table = table_id(sync_id);
        sqlx::query!(
            r#"
            INSERT INTO database_sync_claims
                (sync_id, database_id, source, source_config, owner, table_id)
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
            sync_id,
            database_id.as_uuid(),
            kind.as_ref(),
            config,
            owner,
            claimed_table.as_uuid(),
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(SourceClaim::Pending(sync_id))
    }

    async fn finish_slot(&self, sync: NewSyncRecord) -> Result<FinishedClaim, ClaimError> {
        let (kind, config) = stored_source(&sync.source)?;
        let mut transaction = begin_bounded(&self.pool).await?;
        lock_source_slot(
            &mut transaction,
            sync.database_id,
            &sync.source,
            &sync.created_by,
        )
        .await?;
        // The table's row before the id's lock, in the order a delete of the
        // table takes them; a table already gone fails the insert below.
        sqlx::query_scalar!(
            "SELECT id FROM database_tables WHERE id = $1 FOR KEY SHARE",
            sync.table_id.as_uuid(),
        )
        .fetch_optional(&mut *transaction)
        .await?;
        lock_sync_id(&mut transaction, sync.id).await?;
        // The slot's live sync wins: this claim's, stored by another create,
        // or one a writer that ignores claims stored meanwhile.
        if let Some(live) = live_source_sync(
            &mut transaction,
            sync.database_id,
            &sync.source,
            &sync.created_by,
        )
        .await?
        {
            sqlx::query!(
                "DELETE FROM database_sync_claims WHERE sync_id = $1",
                sync.id
            )
            .execute(&mut *transaction)
            .await?;
            transaction.commit().await?;
            return Ok(FinishedClaim::Live(live));
        }
        // Stored only while the claim stands; a stop ends the claim and
        // tombstones its id in one transaction, under the same id lock. The
        // claim is deleted after the insert, so a table write still holding
        // it commits first.
        let stored = sqlx::query_as!(
            SyncRow,
            r#"
            INSERT INTO database_syncs
                (id, database_id, table_id, created_by, source, source_config, columns,
                    due_traceparent)
            SELECT $1, $2, $3, $4, $5, $6, $7, $8
            WHERE EXISTS (
                    SELECT 1 FROM database_sync_claims
                    WHERE sync_id = $1 AND database_id = $2 AND source = $5
                        AND source_config = $6
                )
                AND NOT EXISTS (SELECT 1 FROM database_sync_tombstones WHERE sync_id = $1)
            ON CONFLICT DO NOTHING
            RETURNING id, database_id, table_id, created_by, source, source_config, columns,
                detached_columns, last_synced_at, last_failure, last_skipped_rows,
                last_read_complete, created_at
            "#,
            sync.id,
            sync.database_id.as_uuid(),
            sync.table_id.as_uuid(),
            sync.created_by.as_ref(),
            kind.as_ref(),
            config,
            serde_json::to_value(&sync.columns)?,
            trace_context::current(),
        )
        .fetch_optional(&mut *transaction)
        .await;
        let stored = match stored {
            // The table went after the claim was read: its delete ended the
            // claim and tombstoned the id.
            Err(error) if foreign_key_violated(&error) => {
                transaction.rollback().await?;
                return Ok(FinishedClaim::Ended);
            }
            stored => stored?,
        };
        sqlx::query!(
            "DELETE FROM database_sync_claims WHERE sync_id = $1",
            sync.id
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(match stored {
            Some(stored) => FinishedClaim::Stored(DatabaseSync::try_from(stored)?),
            None => FinishedClaim::Ended,
        })
    }
}

impl DatabaseSyncsRepo for PgSyncsRepo {
    #[tracing::instrument(skip(self, source, creator), fields(source = source.kind().as_ref(), outcome = tracing::field::Empty), err)]
    async fn claim_source(
        &self,
        database_id: DatabaseId,
        source: &SyncSource,
        creator: &MacroUserIdStr<'static>,
        sync_id: SyncId,
    ) -> Result<SourceClaim, rootcause::Report> {
        let claim = match self.claim_slot(database_id, source, creator, sync_id).await {
            Ok(claim) => claim,
            Err(ClaimError::Busy) => SourceClaim::Busy,
            Err(ClaimError::Failed(report)) => return Err(report),
        };
        tracing::Span::current().record("outcome", claim_outcome(&claim));
        Ok(claim)
    }

    #[tracing::instrument(skip_all, fields(sync_id = %sync.id, outcome = tracing::field::Empty), err)]
    async fn finish_claim(&self, sync: NewSyncRecord) -> Result<FinishedClaim, rootcause::Report> {
        let finished = match self.finish_slot(sync).await {
            Ok(finished) => finished,
            Err(ClaimError::Busy) => FinishedClaim::Busy,
            Err(ClaimError::Failed(report)) => return Err(report),
        };
        tracing::Span::current().record("outcome", finish_outcome(&finished));
        Ok(finished)
    }

    #[tracing::instrument(skip(self, source, creator), fields(source = source.kind().as_ref()), err)]
    async fn source_sync(
        &self,
        database_id: DatabaseId,
        source: &SyncSource,
        creator: &MacroUserIdStr<'static>,
    ) -> Result<Option<DatabaseSync>, rootcause::Report> {
        let mut connection = self.pool.acquire().await?;
        live_source_sync(&mut connection, database_id, source, creator).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn sync(&self, sync_id: SyncId) -> Result<Option<DatabaseSync>, rootcause::Report> {
        sqlx::query_as!(
            SyncRow,
            r#"
            SELECT id, database_id, table_id, created_by, source, source_config, columns,
                detached_columns, last_synced_at, last_failure, last_skipped_rows,
                last_read_complete, created_at
            FROM database_syncs
            WHERE id = $1
            "#,
            sync_id,
        )
        .fetch_optional(&self.pool)
        .await?
        .map(DatabaseSync::try_from)
        .transpose()
    }

    #[tracing::instrument(skip(self), err)]
    async fn database_syncs(
        &self,
        database_id: DatabaseId,
    ) -> Result<Vec<DatabaseSync>, rootcause::Report> {
        sqlx::query_as!(
            SyncRow,
            r#"
            SELECT id, database_id, table_id, created_by, source, source_config, columns,
                detached_columns, last_synced_at, last_failure, last_skipped_rows,
                last_read_complete, created_at
            FROM database_syncs
            WHERE database_id = $1
            ORDER BY created_at, id
            "#,
            database_id.as_uuid(),
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(DatabaseSync::try_from)
        .collect()
    }

    #[tracing::instrument(skip(self), err)]
    async fn delete_sync(
        &self,
        database_id: DatabaseId,
        sync_id: SyncId,
    ) -> Result<bool, rootcause::Report> {
        let mut transaction = self.pool.begin().await?;
        let deleted = unlink(&mut transaction, database_id, sync_id).await?;
        transaction.commit().await?;
        Ok(deleted)
    }

    #[tracing::instrument(skip(self), err)]
    async fn mark_due(
        &self,
        database_id: DatabaseId,
        sync_id: SyncId,
    ) -> Result<bool, rootcause::Report> {
        let marked = sqlx::query!(
            r#"
            UPDATE database_syncs SET due_at = now(), due_traceparent = $3
            WHERE id = $1 AND database_id = $2
            "#,
            sync_id,
            database_id.as_uuid(),
            trace_context::current(),
        )
        .execute(&self.pool)
        .await?;
        Ok(marked.rows_affected() > 0)
    }

    #[tracing::instrument(skip(self, created_by), err)]
    async fn mark_source_due(
        &self,
        created_by: &MacroUserIdStr<'static>,
        kind: SourceKind,
    ) -> Result<(), rootcause::Report> {
        sqlx::query!(
            r#"
            UPDATE database_syncs SET due_at = now(), due_traceparent = $3
            WHERE created_by = $1 AND source = $2
            "#,
            created_by.as_ref(),
            kind.as_ref(),
            trace_context::current(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn claim_due(
        &self,
        lease_for: std::time::Duration,
    ) -> Result<Option<ClaimedSync>, rootcause::Report> {
        let lease = macro_uuid::generate_uuid_v7();
        // The run takes the traceparent that made the sync due, so a later
        // scheduled run does not link to it again; one set while the run
        // holds the lease stays for the run after.
        let row = sqlx::query!(
            r#"
            WITH picked AS (
                SELECT id, due_traceparent FROM database_syncs
                WHERE (lease_expires_at IS NULL AND due_at <= now())
                    OR lease_expires_at < now()
                ORDER BY due_at
                LIMIT 1
                FOR UPDATE SKIP LOCKED
            )
            UPDATE database_syncs
            SET lease_id = $1,
                lease_expires_at = now() + make_interval(secs => $2),
                due_at = 'infinity',
                due_traceparent = NULL,
                -- A run with nowhere to resume starts a scan: it gets a
                -- generation of its own, kept even if the run never finishes.
                scan_generation = scan_generation + (read_cursor IS NULL)::int,
                scan_clean = scan_clean OR read_cursor IS NULL
            FROM picked
            WHERE database_syncs.id = picked.id
            RETURNING database_syncs.id, database_id, table_id, created_by, source,
                source_config, columns, detached_columns, last_synced_at, last_failure,
                last_skipped_rows, last_read_complete, created_at, read_cursor,
                scan_generation, scan_clean, picked.due_traceparent AS traceparent
            "#,
            lease,
            lease_for.as_secs_f64(),
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            let scan = SyncScan {
                generation: row.scan_generation,
                clean: row.scan_clean,
                cursor: row.read_cursor,
            };
            let traceparent = row.traceparent;
            let sync = DatabaseSync::try_from(SyncRow {
                id: row.id,
                database_id: row.database_id,
                table_id: row.table_id,
                created_by: row.created_by,
                source: row.source,
                source_config: row.source_config,
                columns: row.columns,
                detached_columns: row.detached_columns,
                last_synced_at: row.last_synced_at,
                last_failure: row.last_failure,
                last_skipped_rows: row.last_skipped_rows,
                last_read_complete: row.last_read_complete,
                created_at: row.created_at,
            })?;
            Ok(ClaimedSync {
                sync,
                lease,
                scan,
                traceparent,
            })
        })
        .transpose()
    }

    #[tracing::instrument(skip(self), fields(rows), err)]
    async fn row_mappings(&self, sync_id: SyncId) -> Result<Vec<RowMapping>, rootcause::Report> {
        let rows = sqlx::query!(
            r#"
            SELECT external_id, row_id, fingerprint, refused_at, source_revision,
                seen_generation, deferred_at IS NOT NULL AS "deferred!"
            FROM database_sync_rows
            WHERE sync_id = $1
            "#,
            sync_id,
        )
        .fetch_all(&self.pool)
        .await?;
        tracing::Span::current().record("rows", rows.len());
        rows.into_iter()
            .map(|row| {
                let fingerprint = row
                    .fingerprint
                    .map(|bytes| {
                        Fingerprint::try_from(bytes.as_slice()).map_err(|_| {
                            rootcause::report!("a stored fingerprint is {} bytes", bytes.len())
                        })
                    })
                    .transpose()?;
                Ok(RowMapping {
                    external_id: row.external_id,
                    row_id: RowId::from_uuid(row.row_id),
                    fingerprint,
                    refused_at: row.refused_at,
                    revision: row.source_revision,
                    seen_generation: row.seen_generation,
                    deferred: row.deferred,
                })
            })
            .collect()
    }

    #[tracing::instrument(skip(self, lease, rows), fields(rows = rows.len()), err)]
    async fn reserve_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        rows: &[(String, RowId)],
    ) -> Result<bool, rootcause::Report> {
        let external_ids: Vec<String> = rows.iter().map(|(id, _)| id.clone()).collect();
        let row_ids: Vec<Uuid> = rows.iter().map(|(_, row)| row.into_uuid()).collect();
        let mut transaction = self.pool.begin().await?;
        if !lease_held(&mut transaction, sync_id, lease).await? {
            return Ok(false);
        }
        sqlx::query!(
            r#"
            INSERT INTO database_sync_rows (sync_id, external_id, row_id)
            SELECT $1, external_id, row_id
            FROM UNNEST($2::text[], $3::uuid[]) AS reserved(external_id, row_id)
            ON CONFLICT (sync_id, external_id)
                DO UPDATE SET row_id = EXCLUDED.row_id, fingerprint = NULL
            "#,
            sync_id,
            &external_ids,
            &row_ids,
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(skip(self, lease, rows), fields(rows = rows.len()), err)]
    async fn settle_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        rows: &[(String, Option<DateTime<Utc>>)],
    ) -> Result<bool, rootcause::Report> {
        let external_ids: Vec<String> = rows.iter().map(|(id, _)| id.clone()).collect();
        let revisions: Vec<Option<DateTime<Utc>>> =
            rows.iter().map(|(_, revision)| *revision).collect();
        let mut transaction = self.pool.begin().await?;
        if !lease_held(&mut transaction, sync_id, lease).await? {
            return Ok(false);
        }
        sqlx::query!(
            r#"
            UPDATE database_sync_rows AS stored
            SET refused_at = NULL,
                deferred_at = NULL,
                source_revision = GREATEST(stored.source_revision, read.revision)
            FROM UNNEST($2::text[], $3::timestamptz[]) AS read(external_id, revision)
            WHERE stored.sync_id = $1 AND stored.external_id = read.external_id
            "#,
            sync_id,
            &external_ids,
            &revisions as &[Option<DateTime<Utc>>],
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(skip(self, lease, external_ids), fields(rows = external_ids.len()), err)]
    async fn defer_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        external_ids: &[String],
    ) -> Result<bool, rootcause::Report> {
        let mut transaction = self.pool.begin().await?;
        if !lease_held(&mut transaction, sync_id, lease).await? {
            return Ok(false);
        }
        sqlx::query!(
            r#"
            UPDATE database_sync_rows SET deferred_at = now()
            WHERE sync_id = $1 AND external_id = ANY($2) AND deferred_at IS NULL
            "#,
            sync_id,
            external_ids,
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(skip(self, lease, external_ids), fields(rows = external_ids.len()), err)]
    async fn mark_seen(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        generation: i64,
        external_ids: &[String],
    ) -> Result<bool, rootcause::Report> {
        let mut transaction = self.pool.begin().await?;
        if !lease_held(&mut transaction, sync_id, lease).await? {
            return Ok(false);
        }
        sqlx::query!(
            r#"
            UPDATE database_sync_rows SET seen_generation = $2
            WHERE sync_id = $1 AND external_id = ANY($3) AND seen_generation <> $2
            "#,
            sync_id,
            generation,
            external_ids,
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(skip(self, lease, external_ids), fields(rows = external_ids.len()), err)]
    async fn park_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        external_ids: &[String],
    ) -> Result<bool, rootcause::Report> {
        let mut transaction = self.pool.begin().await?;
        if !lease_held(&mut transaction, sync_id, lease).await? {
            return Ok(false);
        }
        // clock_timestamp, not now(): rows parked one after another in a run
        // keep the order they were refused in.
        sqlx::query!(
            r#"
            UPDATE database_sync_rows SET refused_at = clock_timestamp()
            WHERE sync_id = $1 AND external_id = ANY($2)
            "#,
            sync_id,
            external_ids,
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(skip(self, lease, external_ids), fields(rows = external_ids.len()), err)]
    async fn forget_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        external_ids: &[String],
    ) -> Result<bool, rootcause::Report> {
        let mut transaction = self.pool.begin().await?;
        if !lease_held(&mut transaction, sync_id, lease).await? {
            return Ok(false);
        }
        sqlx::query!(
            "DELETE FROM database_sync_rows WHERE sync_id = $1 AND external_id = ANY($2)",
            sync_id,
            external_ids,
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(skip(self, run), err)]
    async fn finish(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        run: FinishedRun,
    ) -> Result<Option<SyncStatus>, rootcause::Report> {
        let finished = sqlx::query!(
            r#"
            UPDATE database_syncs
            SET columns = $3,
                detached_columns = $4,
                last_failure = $5,
                last_synced_at = CASE WHEN $5::text IS NULL THEN now() ELSE last_synced_at END,
                -- What the ledger still lacks, not what this run met: rows
                -- the table refused, reserved and never written, or left
                -- untried, in any part of the scan.
                last_skipped_rows = CASE WHEN $5::text IS NULL THEN (
                    SELECT count(*)::int FROM database_sync_rows
                    WHERE sync_id = $1
                        AND (refused_at IS NOT NULL OR fingerprint IS NULL OR deferred_at IS NOT NULL)
                ) ELSE last_skipped_rows END,
                last_read_complete = CASE WHEN $5::text IS NULL THEN $7 ELSE last_read_complete END,
                read_cursor = $8,
                scan_generation = $9,
                scan_clean = $10,
                due_at = LEAST(due_at, now() + make_interval(secs => $6)),
                lease_id = NULL,
                lease_expires_at = NULL
            WHERE id = $1 AND lease_id = $2 AND lease_expires_at > now()
            RETURNING last_failure, last_synced_at, last_skipped_rows, last_read_complete
            "#,
            sync_id,
            lease,
            serde_json::to_value(&run.columns)?,
            serde_json::to_value(&run.detached_columns)?,
            run.failure.map(|failure| failure.as_ref().to_string()),
            run.next_run_in.as_secs_f64(),
            run.read_complete,
            run.scan.cursor,
            run.scan.generation,
            run.scan.clean,
        )
        .fetch_optional(&self.pool)
        .await?;
        finished
            .map(|row| {
                stored_status(
                    row.last_failure
                        .as_deref()
                        .map(SyncFailure::from_str)
                        .transpose()?,
                    row.last_synced_at,
                    row.last_skipped_rows,
                    row.last_read_complete,
                )
            })
            .transpose()
    }
}
