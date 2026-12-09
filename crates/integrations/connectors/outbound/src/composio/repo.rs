//! The `composio_connections` table: one row per user and app connected
//! through Composio, naming the auth config and Composio's connected account id.

use crate::composio::models::ComposioRow;
use crate::connector_connections::parse_user;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use sqlx::PgPool;

#[cfg(test)]
mod test;

/// The Composio connection rows.
#[derive(Clone)]
pub(crate) struct ComposioRepo {
    pool: PgPool,
}

impl ComposioRepo {
    /// The rows in `pool`'s database.
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Every row the user holds, enabled or not.
    #[tracing::instrument(name = "composio.repo.list", skip_all, err)]
    pub(crate) async fn list(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ComposioRow>, Report> {
        let rows = sqlx::query!(
            r#"
            SELECT user_id, app_slug, server_name, auth_config_id, connected_account_id, enabled
            FROM composio_connections
            WHERE user_id = $1
            ORDER BY app_slug
            "#,
            user.as_ref(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(Report::new)?;

        rows.into_iter()
            .map(|row| {
                Ok(ComposioRow {
                    user: parse_user(&row.user_id)?,
                    app_slug: row.app_slug,
                    server_name: row.server_name,
                    auth_config_id: row.auth_config_id,
                    connected_account_id: row.connected_account_id,
                    enabled: row.enabled,
                })
            })
            .collect()
    }

    /// Every user with an enabled row under any of `slugs`.
    #[tracing::instrument(name = "composio.repo.holders", skip_all, err)]
    pub(crate) async fn holders(
        &self,
        slugs: &[&str],
    ) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let users = sqlx::query_scalar!(
            r#"
            SELECT DISTINCT user_id
            FROM composio_connections
            WHERE app_slug = ANY($1) AND enabled
            ORDER BY user_id
            "#,
            &slugs,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(Report::new)?;

        // One malformed user id must not hide every other holder.
        Ok(users
            .iter()
            .filter_map(|user| {
                parse_user(user)
                    .inspect_err(
                        |error| tracing::warn!(error = ?error, "skipping a malformed user id"),
                    )
                    .ok()
            })
            .collect())
    }

    /// Store `row` as the user's connection to its app and turn it on,
    /// keeping a display name the user gave it before. Answers the
    /// connected account id the row held before, if it held another one.
    #[tracing::instrument(name = "composio.repo.upsert", skip_all, fields(app = %row.app_slug), err)]
    pub(crate) async fn upsert(&self, row: &ComposioRow) -> Result<Option<String>, Report> {
        // The CTE reads the row as it was before this statement changed it.
        let previous = sqlx::query_scalar!(
            r#"
            WITH previous AS (
                SELECT connected_account_id
                FROM composio_connections
                WHERE user_id = $1 AND app_slug = $2
            )
            INSERT INTO composio_connections
                (user_id, app_slug, server_name, auth_config_id, connected_account_id, enabled)
            VALUES ($1, $2, $3, $4, $5, TRUE)
            ON CONFLICT (user_id, app_slug) DO UPDATE
            SET auth_config_id = EXCLUDED.auth_config_id,
                connected_account_id = EXCLUDED.connected_account_id,
                enabled = TRUE,
                updated_at = NOW()
            RETURNING (SELECT connected_account_id FROM previous) AS "previous?"
            "#,
            row.user.as_ref(),
            row.app_slug,
            row.server_name,
            row.auth_config_id,
            row.connected_account_id,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(Report::new)?;

        Ok(previous.filter(|previous| *previous != row.connected_account_id))
    }

    /// Turn the user's rows under `slugs` on or off. Answers how many rows
    /// changed.
    #[tracing::instrument(name = "composio.repo.set_enabled", skip_all, err)]
    pub(crate) async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
        enabled: bool,
    ) -> Result<u64, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let result = sqlx::query!(
            r#"
            UPDATE composio_connections
            SET enabled = $3, updated_at = NOW()
            WHERE user_id = $1 AND app_slug = ANY($2)
            "#,
            user.as_ref(),
            &slugs,
            enabled,
        )
        .execute(&self.pool)
        .await
        .map_err(Report::new)?;

        Ok(result.rows_affected())
    }

    /// Rename the user's rows under `slugs`. Answers how many rows changed.
    #[tracing::instrument(name = "composio.repo.rename", skip_all, err)]
    pub(crate) async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
        name: &str,
    ) -> Result<u64, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let result = sqlx::query!(
            r#"
            UPDATE composio_connections
            SET server_name = $3, updated_at = NOW()
            WHERE user_id = $1 AND app_slug = ANY($2)
            "#,
            user.as_ref(),
            &slugs,
            name,
        )
        .execute(&self.pool)
        .await
        .map_err(Report::new)?;

        Ok(result.rows_affected())
    }

    /// Delete the user's rows under `slugs`.
    #[tracing::instrument(name = "composio.repo.delete", skip_all, err)]
    pub(crate) async fn delete(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
    ) -> Result<(), Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        sqlx::query!(
            r#"
            DELETE FROM composio_connections
            WHERE user_id = $1 AND app_slug = ANY($2)
            "#,
            user.as_ref(),
            &slugs,
        )
        .execute(&self.pool)
        .await
        .map_err(Report::new)?;

        Ok(())
    }
}
