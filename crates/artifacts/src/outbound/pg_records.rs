//! `artifacts`, `team_artifact_settings` and `artifact_reports` in Postgres.

#[cfg(test)]
mod test;

use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

use crate::domain::error::ArtifactError;
use crate::domain::models::{
    NewReport, OpenReport, PublicLinkFacts, TeamArtifactSettings, VersionNumber,
};
use crate::domain::ports::{ArtifactPolicies, ArtifactRecords, ArtifactReports, Attached};

/// The unique constraint that keeps one database to one artifact.
const DATABASE_KEPT_ONCE: &str = "artifacts_database_id_key";

/// The most open reports the review queue lists at once.
const OPEN_REPORTS_LIMIT: i64 = 200;

/// Artifact records over a Postgres pool.
#[derive(Clone)]
pub struct PgArtifactRecords {
    pool: PgPool,
}

impl PgArtifactRecords {
    /// Records stored in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn internal(error: impl Into<anyhow::Error>) -> ArtifactError {
    ArtifactError::Internal(error.into())
}

impl ArtifactRecords for PgArtifactRecords {
    async fn insert(&self, document_id: &str) -> Result<(), ArtifactError> {
        sqlx::query!(
            "INSERT INTO artifacts (document_id) VALUES ($1) ON CONFLICT (document_id) DO NOTHING",
            document_id,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn database(&self, document_id: &str) -> Result<Option<uuid::Uuid>, ArtifactError> {
        let database_id = sqlx::query_scalar!(
            "SELECT database_id FROM artifacts WHERE document_id = $1",
            document_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        Ok(database_id.flatten())
    }

    async fn attach_database(
        &self,
        document_id: &str,
        database_id: uuid::Uuid,
    ) -> Result<Attached, ArtifactError> {
        // An artifact made before its row existed gets one here. The update
        // lands only while the artifact keeps no database, so the first
        // choice stands.
        let attached = sqlx::query_scalar!(
            r#"
            INSERT INTO artifacts (document_id, database_id) VALUES ($1, $2)
            ON CONFLICT (document_id) DO UPDATE SET database_id = EXCLUDED.database_id
            WHERE artifacts.database_id IS NULL
            RETURNING document_id
            "#,
            document_id,
            database_id,
        )
        .fetch_optional(&self.pool)
        .await;

        match attached {
            Ok(Some(_)) => Ok(Attached::Now),
            Ok(None) => self
                .database(document_id)
                .await?
                .map(Attached::Already)
                .ok_or_else(|| internal(anyhow::anyhow!("an artifact lost its database"))),
            Err(sqlx::Error::Database(error)) if error.constraint() == Some(DATABASE_KEPT_ONCE) => {
                Ok(Attached::ToAnother)
            }
            Err(error) => Err(internal(error)),
        }
    }
}

impl ArtifactPolicies for PgArtifactRecords {
    async fn public_link(
        &self,
        document_id: &str,
    ) -> Result<Option<PublicLinkFacts>, ArtifactError> {
        // The owner's team is found the way a team link finds it
        // (`owner_team`); a team that never changed its settings allows
        // nothing.
        let row = sqlx::query!(
            r#"
            SELECT
                COALESCE(sp."linkShare" = 'PUBLIC', false) AS "link_is_public!",
                COALESCE((
                    SELECT s.public_links_enabled
                    FROM owner_team(d.owner) ot
                    JOIN team_artifact_settings s ON s.team_id = ot.team_id
                    LIMIT 1
                ), false) AS "team_allows!"
            FROM "Document" d
            LEFT JOIN "DocumentPermission" dp ON dp."documentId" = d.id
            LEFT JOIN "SharePermission" sp ON sp.id = dp."sharePermissionId"
            WHERE d.id = $1 AND d."fileType" = 'artifact'
            "#,
            document_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        Ok(row.map(|row| PublicLinkFacts {
            link_is_public: row.link_is_public,
            team_allows: row.team_allows,
        }))
    }

    async fn team_settings(
        &self,
        team_id: uuid::Uuid,
    ) -> Result<TeamArtifactSettings, ArtifactError> {
        let enabled = sqlx::query_scalar!(
            "SELECT public_links_enabled FROM team_artifact_settings WHERE team_id = $1",
            team_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        Ok(TeamArtifactSettings {
            public_links_enabled: enabled.unwrap_or_default(),
        })
    }

    async fn set_team_settings(
        &self,
        team_id: uuid::Uuid,
        settings: TeamArtifactSettings,
    ) -> Result<TeamArtifactSettings, ArtifactError> {
        let enabled = sqlx::query_scalar!(
            r#"
            INSERT INTO team_artifact_settings (team_id, public_links_enabled) VALUES ($1, $2)
            ON CONFLICT (team_id) DO UPDATE
            SET public_links_enabled = EXCLUDED.public_links_enabled, updated_at = now()
            RETURNING public_links_enabled
            "#,
            team_id,
            settings.public_links_enabled,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(internal)?;
        Ok(TeamArtifactSettings {
            public_links_enabled: enabled,
        })
    }

    async fn in_owner_team(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
    ) -> Result<bool, ArtifactError> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM "Document" d
                CROSS JOIN LATERAL owner_team(d.owner) ot
                JOIN team_user tu ON tu.team_id = ot.team_id AND tu.user_id = $2
                WHERE d.id = $1
            ) AS "member!"
            "#,
            document_id,
            user.as_ref(),
        )
        .fetch_one(&self.pool)
        .await
        .map_err(internal)
    }

    async fn owned_in_team(
        &self,
        document_id: &str,
        team_id: uuid::Uuid,
    ) -> Result<bool, ArtifactError> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM "Document" d
                CROSS JOIN LATERAL owner_team(d.owner) ot
                WHERE d.id = $1 AND d."fileType" = 'artifact' AND ot.team_id = $2
            ) AS "owned!"
            "#,
            document_id,
            team_id,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(internal)
    }
}

impl ArtifactReports for PgArtifactRecords {
    async fn insert_report(&self, report: &NewReport) -> Result<(), ArtifactError> {
        // The report waits for the owner's team, found the way a team link
        // finds it. A page serves publicly only while that team allows it, so
        // a report of one that serves always has a team.
        let version = i32::try_from(report.version).map_err(internal)?;
        sqlx::query!(
            r#"
            INSERT INTO artifact_reports (id, document_id, team_id, version, reason)
            SELECT $1, d.id, ot.team_id, $3, $4
            FROM "Document" d
            CROSS JOIN LATERAL owner_team(d.owner) ot
            WHERE d.id = $2
            LIMIT 1
            "#,
            report.id,
            report.document_id,
            version,
            report.reason,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn open_reports(&self, team_id: uuid::Uuid) -> Result<Vec<OpenReport>, ArtifactError> {
        let rows = sqlx::query!(
            r#"
            SELECT r.id, r.document_id, d.name, r.version, r.reason, r.created_at
            FROM artifact_reports r
            JOIN "Document" d ON d.id = r.document_id
            WHERE r.team_id = $1 AND r.resolved_at IS NULL
            ORDER BY r.created_at DESC
            LIMIT $2
            "#,
            team_id,
            OPEN_REPORTS_LIMIT,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        rows.into_iter()
            .map(|row| {
                Ok(OpenReport {
                    id: row.id,
                    document_id: row.document_id,
                    name: row.name,
                    version: VersionNumber::try_from(row.version).map_err(internal)?,
                    reason: row.reason,
                    created_at: row.created_at,
                })
            })
            .collect()
    }

    async fn resolve_reports(
        &self,
        document_id: &str,
        resolved_by: &str,
    ) -> Result<u64, ArtifactError> {
        let result = sqlx::query!(
            r#"
            UPDATE artifact_reports SET resolved_at = now(), resolved_by = $2
            WHERE document_id = $1 AND resolved_at IS NULL
            "#,
            document_id,
            resolved_by,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(result.rows_affected())
    }
}
