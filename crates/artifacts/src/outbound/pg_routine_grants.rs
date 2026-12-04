//! Routine grants (`artifact_grants` rows of kind `routine`) in Postgres.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use sqlx::types::Json;
use uuid::Uuid;

use crate::domain::error::ArtifactError;
use crate::domain::refresh::models::{RefreshConfig, RoutineGrant, RoutineRevokeReason};
use crate::domain::refresh::ports::RoutineGrantStore;

/// Routine grants over a Postgres pool.
#[derive(Clone)]
pub struct PgRoutineGrants {
    pool: PgPool,
}

impl PgRoutineGrants {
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
    config: Json<RefreshConfig>,
    approved_by: String,
    team_id: Option<Uuid>,
    approved_at: DateTime<Utc>,
}

impl TryFrom<GrantRow> for RoutineGrant {
    type Error = ArtifactError;

    fn try_from(row: GrantRow) -> Result<Self, Self::Error> {
        Ok(RoutineGrant {
            id: row.id,
            document_id: row.document_id,
            name: row.name,
            routine_id: row.target_id,
            config: row.config.0,
            approved_by: MacroUserIdStr::try_from(row.approved_by)
                .map_err(|error| internal(anyhow::anyhow!("stored approver: {error}")))?,
            team_id: row.team_id,
            approved_at: row.approved_at,
        })
    }
}

impl RoutineGrantStore for PgRoutineGrants {
    async fn live_grants(&self, document_id: &str) -> Result<Vec<RoutineGrant>, ArtifactError> {
        let rows = sqlx::query_as!(
            GrantRow,
            r#"
            SELECT id, document_id, name, target_id AS "target_id!",
                config AS "config: Json<RefreshConfig>", approved_by, team_id, approved_at
            FROM artifact_grants
            WHERE document_id = $1 AND revoked_at IS NULL AND kind = 'routine'
            ORDER BY name
            "#,
            document_id,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        rows.into_iter().map(RoutineGrant::try_from).collect()
    }

    async fn live_grant(
        &self,
        document_id: &str,
        name: &str,
    ) -> Result<Option<RoutineGrant>, ArtifactError> {
        sqlx::query_as!(
            GrantRow,
            r#"
            SELECT id, document_id, name, target_id AS "target_id!",
                config AS "config: Json<RefreshConfig>", approved_by, team_id, approved_at
            FROM artifact_grants
            WHERE document_id = $1 AND name = $2 AND revoked_at IS NULL AND kind = 'routine'
            "#,
            document_id,
            name,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?
        .map(RoutineGrant::try_from)
        .transpose()
    }

    async fn approve(&self, grant: &RoutineGrant) -> Result<(), ArtifactError> {
        let mut transaction = self.pool.begin().await.map_err(internal)?;
        // An artifact's live approvals share one name space, so this replaces
        // whatever live grant had the name, a shared read's included, and
        // drops that read's stored answer with it.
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
                (id, document_id, name, kind, target_id, config, approved_by, team_id, approved_at)
            VALUES ($1, $2, $3, 'routine', $4, $5, $6, $7, $8)
            "#,
            grant.id,
            grant.document_id,
            grant.name,
            grant.routine_id,
            Json(grant.config) as _,
            grant.approved_by.as_ref(),
            grant.team_id,
            grant.approved_at,
        )
        .execute(&mut *transaction)
        .await
        .map_err(internal)?;
        transaction.commit().await.map_err(internal)
    }

    async fn revoke(
        &self,
        grant_id: Uuid,
        reason: RoutineRevokeReason,
        now: DateTime<Utc>,
    ) -> Result<bool, ArtifactError> {
        let revoked = sqlx::query!(
            r#"
            UPDATE artifact_grants
            SET revoked_at = $2, revoked_reason = $3
            WHERE id = $1 AND revoked_at IS NULL AND kind = 'routine'
            "#,
            grant_id,
            now,
            reason.as_str(),
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(revoked.rows_affected() > 0)
    }
}
