//! A create's claim on a database's slot for one source, and its
//! promotion to a stored sync: short transactions whose lock waits are
//! bounded.

use macro_user_id::user_id::MacroUserIdStr;
use models_databases::DatabaseId;
use sqlx::PgPool;

use super::{PgSyncsRepo, SyncRow, live_source_sync, lock_sync_id, stored_source};
use crate::domain::models::{
    DatabaseSync, FinishedClaim, NewSyncRecord, SourceClaim, SyncId, SyncSource,
};
use crate::domain::source::table_id;
use crate::trace_context;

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
pub(super) fn slot_key(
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
pub(super) enum ClaimError {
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

/// A claim's outcome, for its span.
pub(super) fn claim_outcome(claim: &SourceClaim) -> &'static str {
    match claim {
        SourceClaim::Live(_) => "live",
        SourceClaim::Pending(_) => "pending",
        SourceClaim::IdTaken => "id_taken",
        SourceClaim::Busy => "busy",
    }
}

/// A finish's outcome, for its span.
pub(super) fn finish_outcome(finished: &FinishedClaim) -> &'static str {
    match finished {
        FinishedClaim::Stored(_) => "stored",
        FinishedClaim::Live(_) => "live",
        FinishedClaim::Ended => "ended",
        FinishedClaim::Busy => "busy",
    }
}

impl PgSyncsRepo {
    pub(super) async fn claim_slot(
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

    pub(super) async fn finish_slot(
        &self,
        sync: NewSyncRecord,
    ) -> Result<FinishedClaim, ClaimError> {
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
