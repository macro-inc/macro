//! `artifact_versions` in Postgres.

#[cfg(test)]
mod test;

use std::collections::BTreeMap;

use bot_id::BotId;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use sqlx::types::Json;

use crate::domain::error::ArtifactError;
use crate::domain::models::{
    ArtifactVersion, Declares, Publisher, RuntimeVersion, Scene, StoredFile, VersionNumber,
    VersionSummary,
};
use crate::domain::ports::ArtifactVersions;

/// Artifact versions over a Postgres pool.
#[derive(Clone)]
pub struct PgArtifactVersions {
    pool: PgPool,
}

impl PgArtifactVersions {
    /// Versions stored in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn internal(error: impl Into<anyhow::Error>) -> ArtifactError {
    ArtifactError::Internal(error.into())
}

fn number(value: i32) -> Result<VersionNumber, ArtifactError> {
    VersionNumber::try_from(value).map_err(internal)
}

fn publisher(user_id: String, bot_id: Option<uuid::Uuid>) -> Result<Publisher, ArtifactError> {
    Ok(Publisher {
        user_id: MacroUserIdStr::try_from(user_id)
            .map_err(|error| internal(anyhow::anyhow!("stored publisher: {error}")))?,
        bot_id: bot_id.map(BotId::new_from_uuid),
    })
}

struct VersionRow {
    document_id: String,
    number: i32,
    files: Json<BTreeMap<String, StoredFile>>,
    scenes: Json<Vec<Scene>>,
    runtime: String,
    declares: Json<Declares>,
    message: Option<String>,
    user_id: String,
    bot_id: Option<uuid::Uuid>,
    created_at: DateTime<Utc>,
}

impl TryFrom<VersionRow> for ArtifactVersion {
    type Error = ArtifactError;

    fn try_from(row: VersionRow) -> Result<Self, Self::Error> {
        Ok(ArtifactVersion {
            document_id: row.document_id,
            number: number(row.number)?,
            files: row.files.0,
            scenes: row.scenes.0,
            runtime: RuntimeVersion::parse(&row.runtime)
                .ok_or_else(|| internal(anyhow::anyhow!("unknown runtime {:?}", row.runtime)))?,
            declares: row.declares.0,
            message: row.message,
            publisher: publisher(row.user_id, row.bot_id)?,
            created_at: row.created_at,
        })
    }
}

impl ArtifactVersions for PgArtifactVersions {
    #[tracing::instrument(skip(self), err)]
    async fn current_number(
        &self,
        document_id: &str,
    ) -> Result<Option<VersionNumber>, ArtifactError> {
        // The primary key's (document_id, number) order answers this with one
        // backward index probe.
        let current = sqlx::query_scalar!(
            r#"
            SELECT number
            FROM artifact_versions
            WHERE document_id = $1
            ORDER BY number DESC
            LIMIT 1
            "#,
            document_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        current.map(number).transpose()
    }

    #[tracing::instrument(skip(self), err)]
    async fn version(
        &self,
        document_id: &str,
        number: VersionNumber,
    ) -> Result<Option<ArtifactVersion>, ArtifactError> {
        let Ok(number) = i32::try_from(number) else {
            return Ok(None);
        };
        let row = sqlx::query_as!(
            VersionRow,
            r#"
            SELECT
                document_id,
                number,
                files AS "files: Json<BTreeMap<String, StoredFile>>",
                scenes AS "scenes: Json<Vec<Scene>>",
                runtime,
                declares AS "declares: Json<Declares>",
                message,
                user_id,
                bot_id,
                created_at
            FROM artifact_versions
            WHERE document_id = $1 AND number = $2
            "#,
            document_id,
            number,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        row.map(ArtifactVersion::try_from).transpose()
    }

    #[tracing::instrument(skip(self), err)]
    async fn summaries(&self, document_id: &str) -> Result<Vec<VersionSummary>, ArtifactError> {
        let rows = sqlx::query!(
            r#"
            SELECT
                number,
                message,
                user_id,
                bot_id,
                created_at,
                (SELECT count(*) FROM jsonb_each(files)) AS "file_count!",
                (
                    SELECT coalesce(sum((file.value ->> 'size')::bigint), 0)::bigint
                    FROM jsonb_each(files) AS file
                ) AS "total_size!"
            FROM artifact_versions
            WHERE document_id = $1
            ORDER BY number DESC
            "#,
            document_id,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;

        rows.into_iter()
            .map(|row| {
                Ok(VersionSummary {
                    number: number(row.number)?,
                    message: row.message,
                    publisher: publisher(row.user_id, row.bot_id)?,
                    created_at: row.created_at,
                    file_count: u32::try_from(row.file_count).map_err(internal)?,
                    total_size: u64::try_from(row.total_size).map_err(internal)?,
                })
            })
            .collect()
    }

    #[tracing::instrument(skip(self, version), fields(document_id = %version.document_id, number = version.number), err)]
    async fn insert_next(&self, version: &ArtifactVersion) -> Result<bool, ArtifactError> {
        let number = i32::try_from(version.number).map_err(internal)?;
        // Insert only when the previous number is the current one, so numbers
        // stay dense; a concurrent save of the same number loses on the
        // primary key.
        let inserted = sqlx::query!(
            r#"
            INSERT INTO artifact_versions
                (document_id, number, files, scenes, runtime, declares, message, user_id, bot_id, created_at)
            SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10
            WHERE coalesce(
                (SELECT max(number) FROM artifact_versions WHERE document_id = $1),
                0
            ) = $2 - 1
            ON CONFLICT (document_id, number) DO NOTHING
            "#,
            version.document_id,
            number,
            Json(&version.files) as _,
            Json(&version.scenes) as _,
            version.runtime.as_str(),
            Json(&version.declares) as _,
            version.message,
            version.publisher.user_id.as_ref(),
            version.publisher.bot_id.map(BotId::as_uuid),
            version.created_at,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(inserted.rows_affected() == 1)
    }

    #[tracing::instrument(skip(self), err)]
    async fn references(
        &self,
        document_id: &str,
        sha256: &str,
    ) -> Result<Option<StoredFile>, ArtifactError> {
        // An artifact has at most a few hundred versions, each with at most
        // 255 files; this scans one artifact's rows through the primary key.
        let file = sqlx::query_scalar!(
            r#"
            SELECT file.value AS "file!: Json<StoredFile>"
            FROM artifact_versions version
            CROSS JOIN LATERAL jsonb_each(version.files) AS file
            WHERE version.document_id = $1
              AND file.value ->> 'sha256' = $2
            LIMIT 1
            "#,
            document_id,
            sha256,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        Ok(file.map(|file| file.0))
    }
}
