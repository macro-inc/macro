//! A create's claim on a database's slot for one source, and its
//! promotion to a stored sync: short transactions whose lock waits are
//! bounded.
//!
//! # Lock order
//!
//! Every path that touches a synced table's sync takes its locks in this
//! order, each a prefix-ordered subset, never a lower level and then a
//! higher one:
//!
//! 0. the `"User"` row of the user the path acts as (`FOR KEY SHARE`, as the
//!    syncs' and rows' foreign keys take it; a claim's `owner` has none);
//! 1. the `database_entities` row (the database's lifecycle);
//! 2. the `databases` row (its storage);
//! 3. the `database_tables` row, which carries the table's version;
//! 4. the slot's advisory lock (claims and finishes only);
//! 5. the sync id's advisory lock (`lock_sync_id`'s key);
//! 6. the `database_syncs` or `database_sync_claims` row;
//! 7. the id's tombstone and the sync's row ledger, written.
//!
//! | Path | Locks, in order |
//! | --- | --- |
//! | claim (`claim_slot`) | 0, 1 key share, 4, 5, 6 (insert) |
//! | a create's table write (claim fence) | 0, 1 share, 2, 3 for update, 6 share |
//! | a run's write (lease fence) | 0, 1 share, 2, 3 for update, 6 key share, 7 |
//! | finish (`finish_slot`), already promoted | none: two plain reads |
//! | finish, otherwise | 0, 1 key share, 3 key share, 4, 5, 6 (it only reads 7) |
//! | stop (`unlink`) | 5, 6, 7 |
//! | table delete (`database_sync_table_deleted`) | 1 share, 2, 3, then the trigger's 5, 6, 7 |
//! | permanent database delete | 1 exclusive, then its cascade (below) |
//! | profile delete | 0 exclusive, then its cascade (below) |
//!
//! A permanent database delete holds the entity exclusively before
//! anything else, and Postgres then runs its cascade in its own order: the
//! syncs and claims (6, 7) by their foreign keys, then the storage cleanup
//! trigger deletes the `databases` row and its tables (2, 3), whose trigger
//! finds no sync left. Every other path that would hold 2 or 3 holds 1
//! first, so it waits for the delete or finishes before it, and nothing
//! below 1 can be held against the cascade. A profile delete is the same
//! one level up: it holds the `"User"` row exclusively, then cascades to
//! the databases it owns and the syncs it made; every path that acts as
//! that user holds its row first. A claim reaches a profile delete only
//! through its database (its `owner` has no foreign key), so a claim
//! whose owner is gone ends at its next claim or finish, which finds the
//! creator's row missing.
//!
//! The order governs the locks our own paths take. Cascades of unrelated
//! deletes (two profiles, a profile and a table, a profile and a
//! database) run in Postgres' own order and can still cross; those deletes
//! retry the transaction Postgres aborts (`pg_conflict_retry`).
//!
//! A deadlock victim on a claim or a finish answers `Interrupted`, a
//! conflict the caller retries; only a lock wait past [`CLAIM_LOCK_WAIT`]
//! is `Busy`.

use databases_types::DatabaseId;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

use super::{PgSyncsRepo, SyncRow, live_source_sync, lock_sync_id, stored_source};
use crate::trace_context;
use database_syncs_core::models::{
    DatabaseSync, FinishedClaim, NewSyncRecord, SourceClaim, SyncId, SyncSource,
};
use database_syncs_core::source::table_id;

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
    /// A lock it waited for stayed held past [`CLAIM_LOCK_WAIT`].
    Busy,
    /// Its wait was chosen to break a deadlock.
    Interrupted,
    Failed(rootcause::Report),
}

impl From<sqlx::Error> for ClaimError {
    fn from(error: sqlx::Error) -> Self {
        let code = error
            .as_database_error()
            .and_then(|database| database.code().map(|code| code.into_owned()));
        match code.as_deref() {
            // lock_not_available
            Some("55P03") => ClaimError::Busy,
            // deadlock_detected
            Some("40P01") => ClaimError::Interrupted,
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

/// Hold the `"User"` row of the user a claim or finish acts as against the
/// profile's deletion until the transaction ends; `false` when it is gone.
/// `FOR KEY SHARE`, as the foreign keys take it.
async fn lock_user(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user: &MacroUserIdStr<'static>,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query_scalar!(
        r#"SELECT id FROM "User" WHERE id = $1 FOR KEY SHARE"#,
        user.as_ref(),
    )
    .fetch_optional(&mut **transaction)
    .await?
    .is_some())
}

/// Hold the database entity against its permanent deletion until the
/// transaction ends; `false` when it is gone. `FOR KEY SHARE`, as the
/// foreign keys of claims and syncs take it, so it never waits for an edit.
async fn lock_database_entity(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    database_id: DatabaseId,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query_scalar!(
        "SELECT database_id FROM database_entities WHERE database_id = $1 FOR KEY SHARE",
        database_id.as_uuid(),
    )
    .fetch_optional(&mut **transaction)
    .await?
    .is_some())
}

/// Whether a claim under `sync_id` still stands, read without a lock.
async fn claim_stands(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    sync_id: SyncId,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM database_sync_claims WHERE sync_id = $1) AS "stands!""#,
        sync_id,
    )
    .fetch_one(&mut **transaction)
    .await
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
        SourceClaim::Gone => "gone",
        SourceClaim::Interrupted => "interrupted",
    }
}

/// A finish's outcome, for its span.
pub(super) fn finish_outcome(finished: &FinishedClaim) -> &'static str {
    match finished {
        FinishedClaim::Stored(_) => "stored",
        FinishedClaim::Live(_) => "live",
        FinishedClaim::Ended => "ended",
        FinishedClaim::Busy => "busy",
        FinishedClaim::Interrupted => "interrupted",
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
        // The lock order (see the module doc): the creator, the database
        // entity, the slot, then the id. Either deleted meanwhile leaves
        // nothing to sync.
        if !lock_user(&mut transaction, creator).await?
            || !lock_database_entity(&mut transaction, database_id).await?
        {
            return Ok(SourceClaim::Gone);
        }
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
        // Already promoted, by another create of the claim: answered before
        // any lock, so a late finish never waits behind the sync's run or
        // stop.
        if let Some(live) = live_source_sync(
            &mut transaction,
            sync.database_id,
            &sync.source,
            &sync.created_by,
        )
        .await?
            && !claim_stands(&mut transaction, sync.id).await?
        {
            transaction.rollback().await?;
            return Ok(FinishedClaim::Live(live));
        }
        // Only a finish that may insert takes the lock order: the creator,
        // the database entity, the table, the slot, then the id. Any of them
        // gone means the claim was retired with it.
        if !lock_user(&mut transaction, &sync.created_by).await?
            || !lock_database_entity(&mut transaction, sync.database_id).await?
        {
            transaction.rollback().await?;
            return Ok(FinishedClaim::Ended);
        }
        let table = sqlx::query_scalar!(
            "SELECT id FROM database_tables WHERE id = $1 FOR KEY SHARE",
            sync.table_id.as_uuid(),
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if table.is_none() {
            transaction.rollback().await?;
            return Ok(FinishedClaim::Ended);
        }
        lock_source_slot(
            &mut transaction,
            sync.database_id,
            &sync.source,
            &sync.created_by,
        )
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
