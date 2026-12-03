//! Ledger writes fenced on the team claim one write holds: a teammate taking
//! the claim over, or the run's lease lapsing or being adopted, fences the
//! write out.
//!
//! Each fenced write first share-locks its run row and checks the lease
//! there, then locks the ledger row: the run-before-ledger order reviewed
//! approval takes. Adoption (`FOR UPDATE SKIP LOCKED`), renewal, release,
//! cancellation and settlement all update the run row, so none of them can
//! change the lease while a fenced write that passed the check is waiting on
//! its ledger row.

use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::super::{ImportEntityDbRow, PgImportRepo};
use crate::domain::models::{ImportEntity, TEAMMATE_IMPORTED, TEAMMATE_STOPPED, WrittenObject};
use crate::domain::ports::{HeldClaim, HeldFinish, HeldWrite, ImportError, Result, RunLease};

/// Begin a ledger transaction; a fenced one is bounded as reviewed approval
/// is, so it never holds its run row's share lock, which renewal, release,
/// cancellation and settlement wait for, past a few seconds of lock waits.
pub(in crate::outbound::pg_import_repo) async fn begin_held(
    pool: &sqlx::PgPool,
    fenced: bool,
) -> sqlx::Result<sqlx::Transaction<'static, sqlx::Postgres>> {
    let mut transaction = pool.begin().await?;
    if fenced {
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *transaction)
            .await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await?;
    }
    Ok(transaction)
}

/// A lock wait past its timeout (55P03), a statement past its timeout
/// (57014) or a deadlock victim (40P01) is [`ImportError::LedgerBusy`]: the
/// write changed nothing and can be retried; any other error stays one.
pub(in crate::outbound::pg_import_repo) fn bounded(error: sqlx::Error) -> ImportError {
    let code = error
        .as_database_error()
        .and_then(|error| error.code())
        .map(|code| code.into_owned());
    match code.as_deref() {
        Some("55P03" | "57014" | "40P01") => ImportError::LedgerBusy,
        _ => error.into(),
    }
}

/// Lock the rows waiting on ledger row `id`, in id order, before the row
/// itself is updated: a teammate's claim and its wait registration lock
/// their own (waiting) row before the row it waits on, so taking them the
/// other way round could deadlock with them.
async fn lock_waiters(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query_scalar!(
        r#"
        SELECT id FROM import_entity
        WHERE waiting_on = $1 AND status = 'importing'
        ORDER BY id
        FOR UPDATE
        "#,
        id,
    )
    .fetch_all(&mut **transaction)
    .await?;
    Ok(())
}

/// Share-lock the run of the user's ledger row `import_id` while `lease`
/// still holds it: the run is `importing` under that owner and adoption
/// count, and, checked once the lock is held, its lease has not run out by
/// the clock now. The expiry is its own statement: a row qualifies before
/// the lock is waited for, and a locker that releases it unchanged leaves
/// nothing to recheck. Returns whether it does.
async fn lock_lease(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user: &MacroUserIdStr<'static>,
    import_id: Uuid,
    lease: RunLease,
) -> sqlx::Result<bool> {
    let expires = sqlx::query_scalar!(
        r#"
        SELECT run.lease_expires_at FROM import_run AS run
        WHERE run.user_id = $1
          AND run.source = (
              SELECT entity.source FROM import_entity AS entity
              WHERE entity.id = $2 AND entity.user_id = $1
          )
          AND run.status = 'importing' AND run.lease_owner = $3 AND run.adoptions = $4
          AND run.lease_nonce = $6 AND ($5::uuid IS NULL OR run.review_id = $5)
        FOR SHARE OF run
        "#,
        user.as_ref(),
        import_id,
        lease.owner,
        lease.epoch,
        lease.review,
        lease.nonce,
    )
    .fetch_optional(&mut **transaction)
    .await?;
    let Some(Some(expires)) = expires else {
        return Ok(false);
    };
    let live = sqlx::query_scalar!(
        r#"SELECT $1::timestamptz > clock_timestamp() AS "live!""#,
        expires,
    )
    .fetch_one(&mut **transaction)
    .await?;
    Ok(live)
}

impl PgImportRepo {
    /// Record `object` when its row still holds `held`. The row is locked
    /// `FOR SHARE`, so a takeover committing meanwhile (it updates the row)
    /// is waited for and rechecked, never recorded past.
    pub(super) async fn record_held(
        &self,
        user: &MacroUserIdStr<'static>,
        object: &WrittenObject,
        held: HeldClaim,
    ) -> Result<HeldWrite<()>> {
        let mut transaction = begin_held(&self.pool, true).await.map_err(bounded)?;
        if !lock_lease(&mut transaction, user, object.import_id, held.lease)
            .await
            .map_err(bounded)?
        {
            return Ok(HeldWrite::LeaseLost);
        }
        let held_row = sqlx::query_scalar!(
            r#"
            WITH held AS (
                SELECT entity.id FROM import_entity AS entity
                WHERE entity.user_id = $1 AND entity.id = $2 AND entity.status = 'importing'
                  AND ($6::uuid IS NULL OR entity.team_id = $6)
                FOR SHARE OF entity
            ),
            inserted AS (
                INSERT INTO import_entity_written (import_id, kind, object, macro_id)
                SELECT held.id, $3, $4, $5 FROM held
                ON CONFLICT (import_id, kind, object) DO NOTHING
            )
            SELECT EXISTS (SELECT 1 FROM held) AS "held!"
            "#,
            user.as_ref(),
            object.import_id,
            object.kind.as_ref(),
            object.object,
            object.macro_id,
            held.team,
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(bounded)?;
        transaction.commit().await.map_err(bounded)?;
        Ok(if held_row {
            HeldWrite::Done(())
        } else {
            HeldWrite::Skipped
        })
    }

    /// Move one `importing` row to `imported` with the entity it became,
    /// recording `team_id` when given. Without `held` (a Notion or tracker
    /// write) the rows waiting on it are linked to it; with `held` (a CRM
    /// write) they go back to staged with `TEAMMATE_IMPORTED`, to be planned
    /// again, and their users are returned.
    /// With `held`, the row moves only while it still holds that team claim
    /// and the writer's run is `importing` under its live lease (same owner,
    /// same adoption count), and the claim is kept as it is.
    pub(in crate::outbound::pg_import_repo) async fn finish_importing(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        entity_id: &str,
        entity_type: &str,
        team_id: Option<Uuid>,
        held: Option<HeldClaim>,
    ) -> Result<HeldWrite<HeldFinish>> {
        let mut transaction = begin_held(&self.pool, held.is_some())
            .await
            .map_err(bounded)?;
        if let Some(held) = held
            && !lock_lease(&mut transaction, user, id, held.lease)
                .await
                .map_err(bounded)?
        {
            return Ok(HeldWrite::LeaseLost);
        }
        if held.is_some() {
            lock_waiters(&mut transaction, id).await.map_err(bounded)?;
        }
        // A takeover updates the row, so this update waits for it and then
        // rechecks the claim on the row as the takeover left it.
        let row = sqlx::query_as!(
            ImportEntityDbRow,
            r#"
            UPDATE import_entity
            SET status = 'imported', entity_id = $3, entity_type = $4,
                team_id = COALESCE($5, team_id), waiting_on = NULL,
                last_error = NULL, updated_at = NOW()
            WHERE user_id = $1 AND id = $2 AND status = 'importing'
              AND ($6::uuid IS NULL OR team_id = $6)
            RETURNING id, user_id, team_id, source, kind, foreign_id, parent_id, review_id, status,
                      initiator, metadata, entity_id, entity_type, last_error, waiting_on, created_at,
                      updated_at
            "#,
            user.as_ref(),
            id,
            entity_id,
            entity_type,
            team_id,
            held.and_then(|held| held.team),
        )
        .fetch_optional(&mut *transaction)
        .await.map_err(bounded)?;
        let Some(row) = row else {
            return Ok(HeldWrite::Skipped);
        };
        // Its own statement, so it sees waiters that committed while the
        // update above waited for their lock on this row. A held (CRM)
        // finish never links its waiters: each goes back to staged to be
        // planned again, and its own write then reads the copy as its user.
        let released = if held.is_some() {
            super::super::release_waiters(&mut transaction, &[id], TEAMMATE_IMPORTED)
                .await
                .map_err(bounded)?
        } else {
            sqlx::query!(
                r#"
                UPDATE import_entity
                SET status = 'imported', entity_id = $2, entity_type = $3, waiting_on = NULL,
                    last_error = NULL, updated_at = NOW()
                WHERE waiting_on = $1 AND status = 'importing'
                "#,
                id,
                entity_id,
                entity_type,
            )
            .execute(&mut *transaction)
            .await
            .map_err(bounded)?;
            Vec::new()
        };
        transaction.commit().await.map_err(bounded)?;
        Ok(HeldWrite::Done(HeldFinish {
            row: ImportEntity::try_from(row)?,
            released,
        }))
    }

    /// Move one `importing` row back to `staged` with `error`, dropping its
    /// team claim and sending the rows waiting on it back too. With `lease`,
    /// only while that lease still holds the run.
    pub(in crate::outbound::pg_import_repo) async fn fail_importing(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        error: &str,
        lease: Option<RunLease>,
    ) -> Result<HeldWrite<()>> {
        let mut transaction = begin_held(&self.pool, lease.is_some())
            .await
            .map_err(bounded)?;
        if let Some(lease) = lease
            && !lock_lease(&mut transaction, user, id, lease)
                .await
                .map_err(bounded)?
        {
            return Ok(HeldWrite::LeaseLost);
        }
        lock_waiters(&mut transaction, id).await.map_err(bounded)?;
        let result = sqlx::query!(
            r#"
            UPDATE import_entity
            SET status = 'staged', last_error = $3, team_id = NULL, waiting_on = NULL,
                updated_at = NOW()
            WHERE user_id = $1 AND id = $2 AND status = 'importing'
            "#,
            user.as_ref(),
            id,
            error,
        )
        .execute(&mut *transaction)
        .await
        .map_err(bounded)?;
        if result.rows_affected() == 0 {
            return Ok(HeldWrite::Skipped);
        }
        super::super::release_waiters(&mut transaction, &[id], TEAMMATE_STOPPED)
            .await
            .map_err(bounded)?;
        transaction.commit().await.map_err(bounded)?;
        Ok(HeldWrite::Done(()))
    }
}
