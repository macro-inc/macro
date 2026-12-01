//! `artifact_grants` and `artifact_shared_results` in Postgres.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use sqlx::types::Json;
use uuid::Uuid;

use crate::domain::error::ArtifactError;
use crate::domain::shared_reads::models::{
    Answer, ExposingArtifact, GrantConfig, RevokeReason, SharedReadGrant, StoredAnswer,
};
use crate::domain::shared_reads::ports::SharedReadStore;

/// The most artifacts a database's share dialog lists.
const MAX_EXPOSING: i64 = 100;

/// Shared read grants and answers over a Postgres pool.
#[derive(Clone)]
pub struct PgSharedReads {
    pool: PgPool,
}

impl PgSharedReads {
    /// Grants stored in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn internal(error: impl Into<anyhow::Error>) -> ArtifactError {
    ArtifactError::Internal(error.into())
}

struct GrantRow {
    id: Uuid,
    document_id: String,
    name: String,
    target_id: Uuid,
    database_id: Uuid,
    config: Json<GrantConfig>,
    approved_by: String,
    team_id: Option<Uuid>,
    approved_at: DateTime<Utc>,
}

impl TryFrom<GrantRow> for SharedReadGrant {
    type Error = ArtifactError;

    fn try_from(row: GrantRow) -> Result<Self, Self::Error> {
        Ok(SharedReadGrant {
            id: row.id,
            document_id: row.document_id,
            name: row.name,
            saved_query: row.target_id,
            database_id: row.database_id,
            config: row.config.0,
            approved_by: MacroUserIdStr::try_from(row.approved_by)
                .map_err(|error| internal(anyhow::anyhow!("stored approver: {error}")))?,
            team_id: row.team_id,
            approved_at: row.approved_at,
        })
    }
}

fn grants(rows: Vec<GrantRow>) -> Result<Vec<SharedReadGrant>, ArtifactError> {
    rows.into_iter().map(SharedReadGrant::try_from).collect()
}

fn row_count(answer: &Answer) -> Result<i32, ArtifactError> {
    i32::try_from(answer.row_count).map_err(internal)
}

impl SharedReadStore for PgSharedReads {
    async fn live_grants(&self, document_id: &str) -> Result<Vec<SharedReadGrant>, ArtifactError> {
        let rows = sqlx::query_as!(
            GrantRow,
            r#"
            SELECT id, document_id, name, target_id AS "target_id!", database_id AS "database_id!",
                config AS "config: Json<GrantConfig>", approved_by, team_id, approved_at
            FROM artifact_grants
            WHERE document_id = $1 AND revoked_at IS NULL AND kind = 'shared_read'
            ORDER BY name
            "#,
            document_id,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        grants(rows)
    }

    async fn live_grant(
        &self,
        document_id: &str,
        name: &str,
    ) -> Result<Option<SharedReadGrant>, ArtifactError> {
        sqlx::query_as!(
            GrantRow,
            r#"
            SELECT id, document_id, name, target_id AS "target_id!", database_id AS "database_id!",
                config AS "config: Json<GrantConfig>", approved_by, team_id, approved_at
            FROM artifact_grants
            WHERE document_id = $1 AND name = $2 AND revoked_at IS NULL AND kind = 'shared_read'
            "#,
            document_id,
            name,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?
        .map(SharedReadGrant::try_from)
        .transpose()
    }

    async fn answer(&self, grant_id: Uuid) -> Result<Option<StoredAnswer>, ArtifactError> {
        let row = sqlx::query!(
            r#"
            SELECT result, row_count, refreshed_at
            FROM artifact_shared_results
            WHERE grant_id = $1
            "#,
            grant_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        row.map(|row| {
            Ok(StoredAnswer {
                answer: Answer {
                    result: row.result,
                    row_count: u64::try_from(row.row_count).map_err(internal)?,
                },
                refreshed_at: row.refreshed_at,
            })
        })
        .transpose()
    }

    async fn approve(
        &self,
        grant: &SharedReadGrant,
        answer: &StoredAnswer,
        due: Option<DateTime<Utc>>,
    ) -> Result<(), ArtifactError> {
        let mut transaction = self.pool.begin().await.map_err(internal)?;
        sqlx::query!(
            r#"
            WITH replaced AS (
                UPDATE artifact_grants
                SET revoked_at = $3, revoked_reason = 'replaced'
                WHERE document_id = $1 AND name = $2 AND revoked_at IS NULL
                RETURNING id
            )
            DELETE FROM artifact_shared_results
            WHERE grant_id IN (SELECT id FROM replaced)
            "#,
            grant.document_id,
            grant.name,
            grant.approved_at,
        )
        .execute(&mut *transaction)
        .await
        .map_err(internal)?;
        sqlx::query!(
            r#"
            INSERT INTO artifact_grants
                (id, document_id, name, kind, target_id, database_id, config, approved_by, team_id, approved_at)
            VALUES ($1, $2, $3, 'shared_read', $4, $5, $6, $7, $8, $9)
            "#,
            grant.id,
            grant.document_id,
            grant.name,
            grant.saved_query,
            grant.database_id,
            Json(grant.config) as _,
            grant.approved_by.as_ref(),
            grant.team_id,
            grant.approved_at,
        )
        .execute(&mut *transaction)
        .await
        .map_err(internal)?;
        sqlx::query!(
            r#"
            INSERT INTO artifact_shared_results (grant_id, result, row_count, refreshed_at, refresh_due_at)
            VALUES ($1, $2, $3, $4, $5)
            "#,
            grant.id,
            answer.answer.result,
            row_count(&answer.answer)?,
            answer.refreshed_at,
            due,
        )
        .execute(&mut *transaction)
        .await
        .map_err(internal)?;
        transaction.commit().await.map_err(internal)
    }

    async fn revoke(
        &self,
        grant_id: Uuid,
        reason: RevokeReason,
        now: DateTime<Utc>,
    ) -> Result<bool, ArtifactError> {
        let revoked = sqlx::query_scalar!(
            r#"
            WITH revoked AS (
                UPDATE artifact_grants
                SET revoked_at = $2, revoked_reason = $3
                WHERE id = $1 AND revoked_at IS NULL
                RETURNING id
            ), deleted AS (
                DELETE FROM artifact_shared_results
                WHERE grant_id IN (SELECT id FROM revoked)
            )
            SELECT count(*) AS "count!" FROM revoked
            "#,
            grant_id,
            now,
            reason.as_str(),
        )
        .fetch_one(&self.pool)
        .await
        .map_err(internal)?;
        Ok(revoked > 0)
    }

    async fn store_refresh(
        &self,
        grant_id: Uuid,
        answer: &StoredAnswer,
        due: DateTime<Utc>,
    ) -> Result<bool, ArtifactError> {
        let updated = sqlx::query!(
            r#"
            UPDATE artifact_shared_results result
            SET result = $2, row_count = $3, refreshed_at = $4, refresh_due_at = $5,
                claimed_until = NULL
            FROM artifact_grants grant_row
            WHERE result.grant_id = $1
            AND grant_row.id = result.grant_id
            AND grant_row.revoked_at IS NULL
            "#,
            grant_id,
            answer.answer.result,
            row_count(&answer.answer)?,
            answer.refreshed_at,
            due,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(updated.rows_affected() > 0)
    }

    async fn defer_refresh(&self, grant_id: Uuid, due: DateTime<Utc>) -> Result<(), ArtifactError> {
        sqlx::query!(
            r#"
            UPDATE artifact_shared_results
            SET refresh_due_at = $2, claimed_until = NULL
            WHERE grant_id = $1
            "#,
            grant_id,
            due,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn database_changed(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<u64, ArtifactError> {
        let updated = sqlx::query!(
            r#"
            UPDATE artifact_shared_results result
            SET refresh_due_at = $2
            FROM artifact_grants grant_row
            WHERE grant_row.database_id = $1
            AND grant_row.revoked_at IS NULL
            AND grant_row.config->>'frozen' IS DISTINCT FROM 'true'
            AND result.grant_id = grant_row.id
            AND result.refresh_due_at > $2
            "#,
            database_id,
            now,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(updated.rows_affected())
    }

    async fn database_deleted(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<u64, ArtifactError> {
        let revoked = sqlx::query_scalar!(
            r#"
            WITH revoked AS (
                UPDATE artifact_grants
                SET revoked_at = $2, revoked_reason = 'database_deleted'
                WHERE database_id = $1 AND revoked_at IS NULL
                RETURNING id
            ), deleted AS (
                DELETE FROM artifact_shared_results
                WHERE grant_id IN (SELECT id FROM revoked)
            )
            SELECT count(*) AS "count!" FROM revoked
            "#,
            database_id,
            now,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(internal)?;
        u64::try_from(revoked).map_err(internal)
    }

    async fn claim_due(
        &self,
        now: DateTime<Utc>,
        lease_until: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<SharedReadGrant>, ArtifactError> {
        // Lock the due rows no other replica holds, lease them, and answer
        // their grants; a lease that lapses lets another replica take a
        // refresh that died partway. The leased rows are found by key, so a
        // reused plan never scans every answer to join a handful.
        let rows = sqlx::query_as!(
            GrantRow,
            r#"
            WITH due AS (
                SELECT grant_id
                FROM artifact_shared_results
                WHERE refresh_due_at <= $1
                AND (claimed_until IS NULL OR claimed_until < $1)
                ORDER BY refresh_due_at
                LIMIT $3
                FOR UPDATE SKIP LOCKED
            )
            UPDATE artifact_shared_results result
            SET claimed_until = $2
            FROM artifact_grants grant_row
            WHERE result.grant_id = ANY(ARRAY(SELECT grant_id FROM due))
            AND grant_row.id = result.grant_id
            AND grant_row.revoked_at IS NULL
            RETURNING grant_row.id, grant_row.document_id, grant_row.name,
                grant_row.target_id AS "target_id!", grant_row.database_id AS "database_id!",
                grant_row.config AS "config: Json<GrantConfig>", grant_row.approved_by,
                grant_row.team_id, grant_row.approved_at
            "#,
            now,
            lease_until,
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        grants(rows)
    }

    async fn exposing(&self, database_id: Uuid) -> Result<Vec<ExposingArtifact>, ArtifactError> {
        let rows = sqlx::query!(
            r#"
            SELECT grant_row.document_id, document.name,
                array_agg(grant_row.name ORDER BY grant_row.name) AS "reads!"
            FROM artifact_grants grant_row
            JOIN "Document" document ON document.id = grant_row.document_id
            WHERE grant_row.database_id = $1
            AND grant_row.revoked_at IS NULL
            AND document."deletedAt" IS NULL
            GROUP BY grant_row.document_id, document.name
            ORDER BY document.name, grant_row.document_id
            LIMIT $2
            "#,
            database_id,
            MAX_EXPOSING,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        Ok(rows
            .into_iter()
            .map(|row| ExposingArtifact {
                document_id: row.document_id,
                name: row.name,
                reads: row.reads,
            })
            .collect())
    }
}
