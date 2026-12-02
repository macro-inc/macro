//! Ledger writes fenced on the team claim one write holds: a teammate taking
//! the claim over, or the run's lease lapsing, fences the write out.

use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::super::{ImportEntityDbRow, PgImportRepo};
use crate::domain::models::{ImportEntity, WrittenObject};
use crate::domain::ports::{HeldClaim, Result};

impl PgImportRepo {
    /// Record `object` when its row still holds `held`. The row is locked
    /// `FOR SHARE`, so a takeover committing meanwhile (it updates the row)
    /// is waited for and rechecked, never recorded past.
    pub(super) async fn record_held(
        &self,
        user: &MacroUserIdStr<'static>,
        object: &WrittenObject,
        held: HeldClaim,
    ) -> Result<bool> {
        let held_row = sqlx::query_scalar!(
            r#"
            WITH held AS (
                SELECT entity.id FROM import_entity AS entity
                WHERE entity.user_id = $1 AND entity.id = $2 AND entity.status = 'importing'
                  AND entity.team_id = $6
                  AND EXISTS (
                      SELECT 1 FROM import_run AS run
                      WHERE run.user_id = entity.user_id AND run.source = entity.source
                        AND run.status = 'importing' AND run.lease_owner = $7
                        AND run.adoptions = $8 AND run.lease_expires_at > NOW()
                  )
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
            held.lease.owner,
            held.lease.epoch,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(held_row)
    }

    /// Move one `importing` row to `imported` with the entity it became,
    /// recording `team_id` when given, then link the rows waiting on it.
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
    ) -> Result<Option<ImportEntity>> {
        let mut transaction = self.pool.begin().await?;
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
              AND ($6::uuid IS NULL OR (
                  team_id = $5
                  AND EXISTS (
                      SELECT 1 FROM import_run AS run
                      WHERE run.user_id = $1 AND run.source = import_entity.source
                        AND run.status = 'importing' AND run.lease_owner = $6
                        AND run.adoptions = $7 AND run.lease_expires_at > NOW()
                  )
              ))
            RETURNING id, user_id, team_id, source, kind, foreign_id, parent_id, review_id, status,
                      initiator, metadata, entity_id, entity_type, last_error, waiting_on, created_at,
                      updated_at
            "#,
            user.as_ref(),
            id,
            entity_id,
            entity_type,
            team_id,
            held.map(|held| held.lease.owner),
            held.map(|held| held.lease.epoch),
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if row.is_some() {
            // Its own statement, so it sees waiters that committed while the
            // update above waited for their lock on this row.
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
            .await?;
        }
        transaction.commit().await?;
        row.map(ImportEntity::try_from).transpose()
    }
}
