//! `artifact_viewer_consents`, `artifact_rail_pins` and
//! `artifact_home_widgets` in Postgres.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Map, Value};
use sqlx::PgPool;
use sqlx::types::Json;

use crate::domain::error::ArtifactError;
use crate::domain::runtime_models::{
    HomeWidget, MAX_STORED_HOME_WIDGETS, RailPin, ViewerConsent, WidgetSettings,
};
use crate::domain::runtime_ports::{HomeWidgets, RailPins, ViewerConsents};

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
    let granted_at = sqlx::query_scalar!(
        r#"
        SELECT c.granted_at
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
    Ok(granted_at.map(|granted_at| ViewerConsent { granted_at }))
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
        now: DateTime<Utc>,
    ) -> Result<ViewerConsent, ArtifactError> {
        // The partial unique index keeps one live row; a second grant leaves
        // the first in place and reads it back. A row that no longer covers
        // the current code (see `live`) is closed first, so the new grant
        // covers it.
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
            INSERT INTO artifact_viewer_consents (id, document_id, user_id, granted_at)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (document_id, user_id) WHERE revoked_at IS NULL DO NOTHING
            "#,
            uuid::Uuid::now_v7(),
            document_id,
            user.as_ref(),
            now,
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

/// Home widgets over a Postgres pool.
#[derive(Clone)]
pub struct PgHomeWidgets {
    pool: PgPool,
}

impl PgHomeWidgets {
    /// Widgets stored in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// A stored height as the column holds it.
fn height_column(settings: &WidgetSettings) -> Result<Option<i32>, ArtifactError> {
    settings
        .height()
        .map(i32::try_from)
        .transpose()
        .map_err(internal)
}

impl HomeWidgets for PgHomeWidgets {
    async fn list(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<HomeWidget>, ArtifactError> {
        let rows = sqlx::query!(
            r#"
            SELECT w.document_id, d.name, d.owner, w.scene,
                   w.props AS "props: Json<Map<String, Value>>", w.height, w.added_at
            FROM artifact_home_widgets w
            JOIN "Document" d ON d.id = w.document_id
            WHERE w.user_id = $1
              AND d."fileType" = 'artifact'
              AND d."deletedAt" IS NULL
            ORDER BY w.position, w.added_at, w.document_id
            LIMIT $2
            "#,
            user.as_ref(),
            i64::from(MAX_STORED_HOME_WIDGETS),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;

        rows.into_iter()
            .map(|row| {
                let height = row
                    .height
                    .map(u32::try_from)
                    .transpose()
                    .map_err(internal)?;
                Ok(HomeWidget {
                    document_id: row.document_id,
                    name: row.name,
                    owner_id: row.owner,
                    settings: WidgetSettings::new(row.scene, row.props.0, height)?,
                    added_at: row.added_at,
                })
            })
            .collect()
    }

    async fn add(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
        settings: &WidgetSettings,
        now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        // One person's adds take turns, so two at once can't both pass the
        // count below and keep a row the list never reads.
        let mut tx = self.pool.begin().await.map_err(internal)?;
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended('artifact-home-widgets:' || $1, 0))",
            user.as_ref(),
        )
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        sqlx::query!(
            r#"
            INSERT INTO artifact_home_widgets
                (user_id, document_id, position, scene, props, height, added_at)
            SELECT $1, $2,
                   COALESCE(
                       (SELECT max(position) + 1 FROM artifact_home_widgets WHERE user_id = $1),
                       0
                   ),
                   $3, $4, $5, $6
            -- The rows a person keeps, shown or not, stay within what the
            -- list reads, so every widget can be found to remove.
            WHERE (SELECT count(*) FROM artifact_home_widgets WHERE user_id = $1) < $7
            ON CONFLICT (user_id, document_id) DO NOTHING
            "#,
            user.as_ref(),
            document_id,
            settings.scene(),
            Json(settings.props()) as _,
            height_column(settings)?,
            now,
            i64::from(MAX_STORED_HOME_WIDGETS),
        )
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(())
    }

    async fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
        settings: &WidgetSettings,
    ) -> Result<bool, ArtifactError> {
        let result = sqlx::query!(
            r#"
            UPDATE artifact_home_widgets
            SET scene = $3, props = $4, height = $5
            WHERE user_id = $1 AND document_id = $2
            "#,
            user.as_ref(),
            document_id,
            settings.scene(),
            Json(settings.props()) as _,
            height_column(settings)?,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(result.rows_affected() > 0)
    }

    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> Result<(), ArtifactError> {
        sqlx::query!(
            "DELETE FROM artifact_home_widgets WHERE user_id = $1 AND document_id = $2",
            user.as_ref(),
            document_id,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn reorder(
        &self,
        user: &MacroUserIdStr<'static>,
        document_ids: &[String],
    ) -> Result<(), ArtifactError> {
        // Number every widget of the person again: the named ones first, in
        // the order given, then the rest in their current order.
        sqlx::query!(
            r#"
            UPDATE artifact_home_widgets w
            SET position = ordered.position
            FROM (
                SELECT stored.document_id,
                       (row_number() OVER (
                           ORDER BY named.ord NULLS LAST, stored.position,
                                    stored.added_at, stored.document_id
                       ) - 1)::integer AS position
                FROM artifact_home_widgets stored
                LEFT JOIN unnest($2::text[]) WITH ORDINALITY AS named (document_id, ord)
                    ON named.document_id = stored.document_id
                WHERE stored.user_id = $1
            ) ordered
            WHERE w.user_id = $1
              AND w.document_id = ordered.document_id
              AND w.position IS DISTINCT FROM ordered.position
            "#,
            user.as_ref(),
            document_ids,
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
