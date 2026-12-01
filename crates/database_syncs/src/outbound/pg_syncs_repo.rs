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
use std::future::Future;
use uuid::Uuid;

use crate::domain::models::{
    ClaimedSync, DatabaseSync, FinishedRun, NewSyncRecord, SourceKind, SyncFailure, SyncId,
    SyncScan, SyncSource, SyncStatus,
};
use crate::domain::plan::{Fingerprint, RowMapping};
use crate::domain::ports::{CreateClaim, DatabaseSyncsRepo, WrittenRow};
use crate::trace_context;

/// How long a write may hold a sync's lease row; under the session's own
/// `idle_in_transaction_session_timeout` (120 s), so the lock is always let
/// go by this transaction, never by the session ending.
const HELD_WRITE_LIMIT: std::time::Duration = std::time::Duration::from_secs(90);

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
        let skipped_rows = u32::try_from(row.last_skipped_rows)
            .map_err(|_| rootcause::report!("stored skipped rows are negative"))?;
        let status = match (failure, row.last_synced_at) {
            (Some(failure), _) => SyncStatus::Failed { failure },
            (None, Some(_)) if skipped_rows == 0 && row.last_read_complete => SyncStatus::Synced,
            (None, Some(_)) => SyncStatus::Partial {
                skipped_rows,
                read_complete: row.last_read_complete,
            },
            (None, None) => SyncStatus::Pending,
        };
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

impl DatabaseSyncsRepo for PgSyncsRepo {
    #[tracing::instrument(skip_all, fields(sync_id = %sync.id), err)]
    async fn insert_sync(&self, sync: NewSyncRecord) -> Result<(), rootcause::Report> {
        let (kind, config) = stored_source(&sync.source)?;
        sqlx::query!(
            r#"
            INSERT INTO database_syncs
                (id, database_id, table_id, created_by, source, source_config, columns,
                    due_traceparent)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (id) DO NOTHING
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
        .execute(&self.pool)
        .await?;
        Ok(())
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
        let deleted = sqlx::query!(
            "DELETE FROM database_syncs WHERE id = $1 AND database_id = $2",
            sync_id,
            database_id.as_uuid(),
        )
        .execute(&self.pool)
        .await?;
        Ok(deleted.rows_affected() > 0)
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
                due_traceparent = NULL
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
                seen_generation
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
                })
            })
            .collect()
    }

    #[tracing::instrument(skip(self, lease, work), err)]
    async fn while_holding<Work>(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        work: Work,
    ) -> Result<Option<Work::Output>, rootcause::Report>
    where
        Work: Future + Send,
        Work::Output: Send,
    {
        // The lock on the sync's row lasts until this transaction ends, after
        // `work`: a delete waits for `work` to commit and a takeover skips the
        // row, so nothing `work` commits can land after either. `work` takes
        // a second connection while this one waits, and is cut off well
        // before the session would end itself for idling.
        let mut transaction = self.pool.begin().await?;
        sqlx::query_scalar!(
            "SELECT set_config('idle_in_transaction_session_timeout', '120s', true)"
        )
        .fetch_one(&mut *transaction)
        .await?;
        if !lease_held(&mut transaction, sync_id, lease).await? {
            return Ok(None);
        }
        let output = tokio::time::timeout(HELD_WRITE_LIMIT, work)
            .await
            .map_err(|_| rootcause::report!("a write under the lease ran too long"))?;
        transaction.commit().await?;
        Ok(Some(output))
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
    async fn record_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        rows: &[WrittenRow],
    ) -> Result<bool, rootcause::Report> {
        let external_ids: Vec<String> = rows.iter().map(|row| row.external_id.clone()).collect();
        let row_ids: Vec<Uuid> = rows.iter().map(|row| row.row_id.into_uuid()).collect();
        let fingerprints: Vec<Vec<u8>> = rows.iter().map(|row| row.fingerprint.to_vec()).collect();
        let revisions: Vec<Option<DateTime<Utc>>> = rows.iter().map(|row| row.revision).collect();
        let mut transaction = self.pool.begin().await?;
        if !lease_held(&mut transaction, sync_id, lease).await? {
            return Ok(false);
        }
        sqlx::query!(
            r#"
            INSERT INTO database_sync_rows
                (sync_id, external_id, row_id, fingerprint, source_revision)
            SELECT $1, external_id, row_id, fingerprint, source_revision
            FROM UNNEST($2::text[], $3::uuid[], $4::bytea[], $5::timestamptz[])
                AS written(external_id, row_id, fingerprint, source_revision)
            ON CONFLICT (sync_id, external_id)
                DO UPDATE SET row_id = EXCLUDED.row_id,
                    fingerprint = EXCLUDED.fingerprint,
                    source_revision = EXCLUDED.source_revision,
                    refused_at = NULL
            "#,
            sync_id,
            &external_ids,
            &row_ids,
            &fingerprints,
            &revisions as &[Option<DateTime<Utc>>],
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

    #[tracing::instrument(skip(self, created_by, source), err)]
    async fn claim_create(
        &self,
        sync_id: SyncId,
        created_by: &MacroUserIdStr<'static>,
        source: &SyncSource,
    ) -> Result<CreateClaim, rootcause::Report> {
        let (kind, config) = stored_source(source)?;
        // One statement: the claim this inserts, or the one already stored.
        let row = sqlx::query!(
            r#"
            WITH inserted AS (
                INSERT INTO database_sync_creates (sync_id, created_by, source, source_config)
                VALUES ($1, $2, $3, $4)
                ON CONFLICT (sync_id) DO NOTHING
                RETURNING created_by, source, source_config, created_at
            )
            SELECT created_by AS "created_by!", source AS "source!",
                source_config AS "source_config!", created_at AS "created_at!"
            FROM inserted
            UNION ALL
            SELECT created_by, source, source_config, created_at
            FROM database_sync_creates
            WHERE sync_id = $1 AND NOT EXISTS (SELECT 1 FROM inserted)
            "#,
            sync_id,
            created_by.as_ref(),
            kind.as_ref(),
            config,
        )
        .fetch_optional(&self.pool)
        .await?;
        // A claim another attempt committed while this statement ran is
        // outside its snapshot: read it with a fresh one.
        let row = match row {
            Some(row) => (
                row.created_by,
                row.source,
                row.source_config,
                row.created_at,
            ),
            None => {
                let row = sqlx::query!(
                    r#"
                    SELECT created_by, source, source_config, created_at
                    FROM database_sync_creates
                    WHERE sync_id = $1
                    "#,
                    sync_id,
                )
                .fetch_one(&self.pool)
                .await?;
                (
                    row.created_by,
                    row.source,
                    row.source_config,
                    row.created_at,
                )
            }
        };
        let (created_by, source, source_config, created_at) = row;
        Ok(CreateClaim {
            created_by: MacroUserIdStr::try_from(created_by)
                .map_err(|error| rootcause::report!("stored creator is not a user id: {error}"))?,
            source: read_source(&source, source_config)?,
            created_at,
        })
    }

    #[tracing::instrument(skip(self), err)]
    async fn abandoned_create(
        &self,
        retry_in: std::time::Duration,
    ) -> Result<Option<(SyncId, CreateClaim)>, rootcause::Report> {
        let row = sqlx::query!(
            r#"
            UPDATE database_sync_creates
            SET retry_at = now() + make_interval(secs => $1)
            WHERE sync_id = (
                SELECT sync_id FROM database_sync_creates
                WHERE retry_at <= now()
                ORDER BY retry_at
                LIMIT 1
                FOR UPDATE SKIP LOCKED
            )
            RETURNING sync_id, created_by, source, source_config, created_at
            "#,
            retry_in.as_secs_f64(),
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok((
                row.sync_id,
                CreateClaim {
                    created_by: MacroUserIdStr::try_from(row.created_by).map_err(|error| {
                        rootcause::report!("stored creator is not a user id: {error}")
                    })?,
                    source: read_source(&row.source, row.source_config)?,
                    created_at: row.created_at,
                },
            ))
        })
        .transpose()
    }

    #[tracing::instrument(skip(self), err)]
    async fn drop_claim(&self, sync_id: SyncId) -> Result<(), rootcause::Report> {
        sqlx::query!(
            "DELETE FROM database_sync_creates WHERE sync_id = $1",
            sync_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip(self, run), err)]
    async fn finish(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        run: FinishedRun,
    ) -> Result<bool, rootcause::Report> {
        let finished = sqlx::query!(
            r#"
            UPDATE database_syncs
            SET columns = $3,
                detached_columns = $4,
                last_failure = $5,
                last_synced_at = CASE WHEN $5::text IS NULL THEN now() ELSE last_synced_at END,
                last_skipped_rows = CASE WHEN $5::text IS NULL THEN $7 ELSE last_skipped_rows END,
                last_read_complete = CASE WHEN $5::text IS NULL THEN $8 ELSE last_read_complete END,
                read_cursor = $9,
                scan_generation = $10,
                scan_clean = $11,
                due_at = LEAST(due_at, now() + make_interval(secs => $6)),
                lease_id = NULL,
                lease_expires_at = NULL
            WHERE id = $1 AND lease_id = $2 AND lease_expires_at > now()
            "#,
            sync_id,
            lease,
            serde_json::to_value(&run.columns)?,
            serde_json::to_value(&run.detached_columns)?,
            run.failure.map(|failure| failure.as_ref().to_string()),
            run.next_run_in.as_secs_f64(),
            i32::try_from(run.skipped_rows).unwrap_or(i32::MAX),
            run.read_complete,
            run.scan.cursor,
            run.scan.generation,
            run.scan.clean,
        )
        .execute(&self.pool)
        .await?;
        Ok(finished.rows_affected() > 0)
    }
}
