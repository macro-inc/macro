//! Previews in the `artifacts` table: the newest version pictured, and the
//! renderer's queue (`preview_due_at`, through `artifacts_preview_due_idx`).

use chrono::{DateTime, Utc};

use super::{PgArtifactRecords, internal};
use crate::domain::error::ArtifactError;
use crate::domain::models::VersionNumber;
use crate::domain::preview::models::DuePreview;
use crate::domain::preview::ports::PreviewStore;
use crate::domain::preview::service::RENDER_LEASE;

/// How long a render may take, in the seconds Postgres intervals take: a
/// shared read withdrawn that long before a render finished may still be in
/// its picture.
const RENDER_LEASE_SECONDS: f64 = RENDER_LEASE.as_secs() as f64;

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
        // Stale by age, or because a shared read the picture may show was
        // withdrawn since the last render was tried. A render that gave up
        // after the withdrawal counts as tried, so a page that keeps failing
        // is asked for once a day, as any other, while `preview_version`
        // keeps its old picture hidden.
        let asked = sqlx::query!(
            r#"
            UPDATE artifacts a
            SET preview_due_at = $2, preview_attempts = 0
            WHERE a.document_id = $1
              AND a.preview_due_at IS NULL
              AND (
                a.preview_checked_at IS NULL
                OR a.preview_checked_at < $3
                OR EXISTS (
                    SELECT 1 FROM artifact_grants g
                    WHERE g.document_id = a.document_id
                      AND g.kind = 'shared_read'
                      AND g.revoked_at >= a.preview_checked_at - make_interval(secs => $4)
                )
              )
            "#,
            document_id,
            now,
            stale_before,
            RENDER_LEASE_SECONDS,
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
                preview_rendered_at = $3,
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
        // No picture while a shared read it may show was withdrawn since it
        // was rendered; the reader's request above asked for a new one.
        let version = sqlx::query_scalar!(
            r#"
            SELECT a.preview_version
            FROM artifacts a
            WHERE a.document_id = $1
              AND NOT EXISTS (
                SELECT 1 FROM artifact_grants g
                WHERE g.document_id = a.document_id
                  AND g.kind = 'shared_read'
                  AND g.revoked_at >= COALESCE(a.preview_rendered_at, a.preview_checked_at)
                    - make_interval(secs => $2)
              )
            "#,
            document_id,
            RENDER_LEASE_SECONDS,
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
