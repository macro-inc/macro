//! Previews in the `artifacts` table: the newest version pictured, and the
//! renderer's queue (`preview_due_at`, through `artifacts_preview_due_idx`).

use chrono::{DateTime, Utc};

use super::{PgArtifactRecords, internal};
use crate::domain::error::ArtifactError;
use crate::domain::models::VersionNumber;
use crate::domain::preview::models::DuePreview;
use crate::domain::preview::ports::PreviewStore;

fn stored_version(version: VersionNumber) -> Result<i32, ArtifactError> {
    i32::try_from(version).map_err(internal)
}

impl PreviewStore for PgArtifactRecords {
    async fn request(&self, document_id: &str, due_at: DateTime<Utc>) -> Result<(), ArtifactError> {
        // LEAST skips a null: a render not yet due becomes due at `due_at`,
        // and one due sooner stays so.
        sqlx::query!(
            r#"
            UPDATE artifacts
            SET preview_due_at = LEAST(preview_due_at, $2), preview_attempts = 0
            WHERE document_id = $1
            "#,
            document_id,
            due_at,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn request_if_stale(
        &self,
        document_id: &str,
        now: DateTime<Utc>,
        stale_before: DateTime<Utc>,
    ) -> Result<bool, ArtifactError> {
        let asked = sqlx::query!(
            r#"
            UPDATE artifacts
            SET preview_due_at = $2, preview_attempts = 0
            WHERE document_id = $1
              AND preview_due_at IS NULL
              AND (preview_checked_at IS NULL OR preview_checked_at < $3)
            "#,
            document_id,
            now,
            stale_before,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?
        .rows_affected();
        Ok(asked > 0)
    }

    async fn claim_due(
        &self,
        now: DateTime<Utc>,
        lease_until: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<DuePreview>, ArtifactError> {
        let rows = sqlx::query!(
            r#"
            UPDATE artifacts AS a
            SET preview_due_at = $2, preview_attempts = a.preview_attempts + 1
            FROM (
                SELECT document_id FROM artifacts
                WHERE preview_due_at <= $1
                ORDER BY preview_due_at
                LIMIT $3
                FOR UPDATE SKIP LOCKED
            ) AS due
            WHERE a.document_id = due.document_id
            RETURNING a.document_id, a.preview_due_at AS "lease_until!", a.preview_attempts,
                a.database_id
            "#,
            now,
            lease_until,
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        Ok(rows
            .into_iter()
            .map(|row| DuePreview {
                document_id: row.document_id,
                lease_until: row.lease_until,
                attempts: u8::try_from(row.preview_attempts).unwrap_or(u8::MAX),
                own_database_id: row.database_id,
            })
            .collect())
    }

    async fn rendered(
        &self,
        due: &DuePreview,
        version: VersionNumber,
        now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        // GREATEST skips a null, so the first render sets the version, and a
        // slower render of an older version never replaces a newer one.
        sqlx::query!(
            r#"
            UPDATE artifacts
            SET preview_version = GREATEST(preview_version, $2),
                preview_checked_at = $3,
                preview_attempts = 0,
                preview_due_at = CASE WHEN preview_due_at = $4 THEN NULL ELSE preview_due_at END
            WHERE document_id = $1
            "#,
            due.document_id,
            stored_version(version)?,
            now,
            due.lease_until,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn gave_up(&self, due: &DuePreview, now: DateTime<Utc>) -> Result<(), ArtifactError> {
        sqlx::query!(
            r#"
            UPDATE artifacts
            SET preview_checked_at = $2,
                preview_due_at = CASE WHEN preview_due_at = $3 THEN NULL ELSE preview_due_at END
            WHERE document_id = $1
            "#,
            due.document_id,
            now,
            due.lease_until,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn preview_version(
        &self,
        document_id: &str,
    ) -> Result<Option<VersionNumber>, ArtifactError> {
        let version = sqlx::query_scalar!(
            r#"SELECT preview_version FROM artifacts WHERE document_id = $1"#,
            document_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?
        .flatten();
        version
            .map(|version| VersionNumber::try_from(version).map_err(internal))
            .transpose()
    }
}
