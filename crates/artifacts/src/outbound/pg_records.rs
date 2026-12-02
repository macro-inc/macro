//! `artifacts`, `team_artifact_settings` and `artifact_reports` in Postgres.

mod gallery;
mod previews;
#[cfg(test)]
mod test;

use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::{
    access_level::AccessLevel,
    channel_share_permission::{UpdateChannelSharePermission, UpdateOperation},
};
use share_permission_db_utils::InsertChannelSharePermissionResult;
use sqlx::PgPool;

use crate::domain::error::ArtifactError;
use crate::domain::models::{
    NewReport, OpenReport, PublicLinkFacts, RemixOrigin, TeamArtifactSettings, VersionNumber,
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
    async fn share_with_origin_channel(
        &self,
        document_id: &str,
        session_id: uuid::Uuid,
    ) -> Result<Option<uuid::Uuid>, ArtifactError> {
        // The channel the session's first message sits in, else its agent
        // conversation's channel; never a private chat with an agent.
        let channel_id = sqlx::query_scalar!(
            r#"SELECT origin.channel_id AS "channel_id!"
               FROM (
                   SELECT message.parent_entity_id::uuid AS channel_id, 0 AS rank
                   FROM agent_session session
                   JOIN comms_messages message ON message.id = session.originating_message_id
                   WHERE session.id = $1 AND message.parent_entity_type = 'channel'
                   UNION ALL
                   SELECT conversation.channel_id, 1 AS rank
                   FROM agent_conversation_sessions conversation
                   WHERE conversation.session_id = $1
               ) origin
               WHERE NOT EXISTS (
                   SELECT 1 FROM comms_channel_agents agent
                   WHERE agent.channel_id = origin.channel_id AND agent.kind = 'direct'
               )
               ORDER BY origin.rank
               LIMIT 1"#,
            session_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        let Some(channel_id) = channel_id else {
            return Ok(None);
        };

        let level = AccessLevel::Comment;
        let share_permission_id =
            share_permission_db_utils::get_share_permission_id(&self.pool, document_id, "document")
                .await
                .map_err(internal)?;
        let mut transaction = self.pool.begin().await.map_err(internal)?;
        let inserted = share_permission_db_utils::insert_channel_share_permission(
            &mut *transaction,
            &share_permission_id,
            &channel_id.to_string(),
            level,
        )
        .await
        .map_err(internal)?;
        if inserted == InsertChannelSharePermissionResult::AlreadyExists {
            return Ok(Some(channel_id));
        }
        entity_access_db_utils::update_entity_access_channel_share_permissions(
            &mut transaction,
            &uuid::Uuid::parse_str(document_id).map_err(internal)?,
            entity_access_db_utils::EntityType::Document,
            &[UpdateChannelSharePermission {
                channel_id: channel_id.to_string(),
                operation: UpdateOperation::Add,
                access_level: Some(level),
            }],
        )
        .await
        .map_err(internal)?;
        transaction.commit().await.map_err(internal)?;
        Ok(Some(channel_id))
    }

    async fn insert(
        &self,
        document_id: &str,
        remixed_from: Option<&RemixOrigin>,
    ) -> Result<(), ArtifactError> {
        let version = remixed_from
            .map(|origin| i32::try_from(origin.version))
            .transpose()
            .map_err(internal)?;
        sqlx::query!(
            r#"
            INSERT INTO artifacts (document_id, remixed_from_document_id, remixed_from_version)
            VALUES ($1, $2, $3)
            ON CONFLICT (document_id) DO NOTHING
            "#,
            document_id,
            remixed_from.and_then(|origin| origin.document_id.as_deref()),
            version,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn remix_origin(&self, document_id: &str) -> Result<Option<RemixOrigin>, ArtifactError> {
        let row = sqlx::query!(
            r#"
            SELECT remixed_from_document_id, remixed_from_version AS "remixed_from_version!"
            FROM artifacts
            WHERE document_id = $1 AND remixed_from_version IS NOT NULL
            "#,
            document_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        row.map(|row| {
            Ok(RemixOrigin {
                document_id: row.remixed_from_document_id,
                version: VersionNumber::try_from(row.remixed_from_version).map_err(internal)?,
            })
        })
        .transpose()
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
        crate::outbound::pg_runtime::in_owner_organization(&self.pool, user, document_id).await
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
