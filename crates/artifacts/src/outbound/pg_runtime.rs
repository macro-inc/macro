//! `artifact_viewer_consents` and `artifact_rail_pins` in Postgres.

#[cfg(test)]
mod test;

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

use crate::domain::error::ArtifactError;
use crate::domain::runtime_models::{RailPin, ViewerConsent};
use crate::domain::runtime_ports::{RailPins, ViewerConsents};

fn internal(error: impl Into<anyhow::Error>) -> ArtifactError {
    ArtifactError::Internal(error.into())
}

/// `user`'s consent to `document_id`'s page, while it still covers the
/// current code.
async fn live_consent<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    document_id: &str,
    user: &MacroUserIdStr<'static>,
) -> Result<Option<ViewerConsent>, ArtifactError> {
    // A consent covers the code of whoever published the version the
    // person agreed to, and their own. A version someone else published
    // since then is code they never saw, so they are asked again. The
    // version agreed to is read once (one backward probe of the primary
    // key), so the check stays linear in the artifact's versions.
    let consent = sqlx::query!(
        r#"
        SELECT c.granted_at, c.apps
        FROM artifact_viewer_consents c
        LEFT JOIN LATERAL (
            SELECT v.user_id
            FROM artifact_versions v
            WHERE v.document_id = c.document_id
            AND v.created_at <= c.granted_at
            ORDER BY v.number DESC
            LIMIT 1
        ) agreed ON true
        WHERE c.document_id = $1 AND c.user_id = $2 AND c.revoked_at IS NULL
        AND NOT EXISTS (
            SELECT 1
            FROM artifact_versions v
            WHERE v.document_id = c.document_id
            AND v.created_at > c.granted_at
            AND v.user_id <> c.user_id
            AND v.user_id IS DISTINCT FROM agreed.user_id
        )
        "#,
        document_id,
        user.as_ref(),
    )
    .fetch_optional(executor)
    .await
    .map_err(internal)?;
    Ok(consent.map(|consent| ViewerConsent {
        granted_at: consent.granted_at,
        apps: consent.apps.into_iter().collect(),
    }))
}

/// Viewer consents over a Postgres pool.
#[derive(Clone)]
pub struct PgViewerConsents {
    pool: PgPool,
}

impl PgViewerConsents {
    /// Consents stored in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl ViewerConsents for PgViewerConsents {
    async fn live(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Option<ViewerConsent>, ArtifactError> {
        live_consent(&self.pool, document_id, user).await
    }

    async fn grant(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
        apps: &BTreeSet<String>,
        now: DateTime<Utc>,
    ) -> Result<ViewerConsent, ArtifactError> {
        // The partial unique index keeps one live row; a second grant keeps
        // the first's time, adds its apps, and reads it back. A row that no
        // longer covers the current code (see `live_consent`) is closed
        // first, so the new grant covers it.
        let apps: Vec<String> = apps.iter().cloned().collect();
        let mut transaction = self.pool.begin().await.map_err(internal)?;
        let still_covers = live_consent(&mut *transaction, document_id, user).await?;
        if still_covers.is_none() {
            sqlx::query!(
                r#"
                UPDATE artifact_viewer_consents
                SET revoked_at = GREATEST($3, granted_at)
                WHERE document_id = $1 AND user_id = $2 AND revoked_at IS NULL
                "#,
                document_id,
                user.as_ref(),
                now,
            )
            .execute(&mut *transaction)
            .await
            .map_err(internal)?;
        }
        sqlx::query!(
            r#"
            INSERT INTO artifact_viewer_consents (id, document_id, user_id, granted_at, apps)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (document_id, user_id) WHERE revoked_at IS NULL
            DO UPDATE SET apps = ARRAY(
                SELECT DISTINCT app
                FROM unnest(artifact_viewer_consents.apps || EXCLUDED.apps) AS app
                ORDER BY app
            )
            "#,
            uuid::Uuid::now_v7(),
            document_id,
            user.as_ref(),
            now,
            &apps,
        )
        .execute(&mut *transaction)
        .await
        .map_err(internal)?;
        transaction.commit().await.map_err(internal)?;
        self.live(document_id, user).await?.ok_or_else(|| {
            internal(anyhow::anyhow!(
                "a consent was granted and withdrawn at once"
            ))
        })
    }

    async fn revoke(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
        now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        sqlx::query!(
            r#"
            UPDATE artifact_viewer_consents
            SET revoked_at = GREATEST($3, granted_at)
            WHERE document_id = $1 AND user_id = $2 AND revoked_at IS NULL
            "#,
            document_id,
            user.as_ref(),
            now,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }
}

/// Rail pins over a Postgres pool.
#[derive(Clone)]
pub struct PgRailPins {
    pool: PgPool,
}

impl PgRailPins {
    /// Pins stored in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl RailPins for PgRailPins {
    async fn list(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<RailPin>, ArtifactError> {
        let rows = sqlx::query!(
            r#"
            SELECT p.document_id, d.name, p.pinned_at
            FROM artifact_rail_pins p
            JOIN "Document" d ON d.id = p.document_id
            WHERE p.user_id = $1
              AND d."fileType" = 'artifact'
              AND d."deletedAt" IS NULL
            ORDER BY p.pinned_at, p.document_id
            LIMIT 64
            "#,
            user.as_ref(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        Ok(rows
            .into_iter()
            .map(|row| RailPin {
                document_id: row.document_id,
                name: row.name,
                pinned_at: row.pinned_at,
            })
            .collect())
    }

    async fn pin(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        sqlx::query!(
            r#"
            INSERT INTO artifact_rail_pins (user_id, document_id, pinned_at)
            SELECT $1, $2, $3
            -- The rows a person keeps, shown or not, stay within what the
            -- list reads (`LIMIT 64`), so every pin can be found to unpin.
            WHERE (SELECT count(*) FROM artifact_rail_pins WHERE user_id = $1) < 64
            ON CONFLICT (user_id, document_id) DO NOTHING
            "#,
            user.as_ref(),
            document_id,
            now,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn unpin(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> Result<(), ArtifactError> {
        sqlx::query!(
            "DELETE FROM artifact_rail_pins WHERE user_id = $1 AND document_id = $2",
            user.as_ref(),
            document_id,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }
}

/// Whether `user` is in the organization of `document_id`'s owner: a team the
/// owner belongs to, found as a team link finds it (`owner_team`).
pub async fn in_owner_organization(
    pool: &PgPool,
    user: &MacroUserIdStr<'static>,
    document_id: &str,
) -> Result<bool, ArtifactError> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM "Document" d
            CROSS JOIN LATERAL owner_team(d.owner) owner_team
            JOIN team_user tu
              ON tu.team_id = owner_team.team_id
             AND tu.user_id = $2
            WHERE d.id = $1
        ) AS "same!"
        "#,
        document_id,
        user.as_ref(),
    )
    .fetch_one(pool)
    .await
    .map_err(internal)
}
