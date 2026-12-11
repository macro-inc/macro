//! Connection rows owned by the connector service.

use integrations_outbound::parse_user;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use sqlx::PgPool;

#[cfg(test)]
mod test;

/// One connector connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionRow {
    /// The user holding it.
    pub user: MacroUserIdStr<'static>,
    /// The slug it is stored under, e.g. `slack_v2`.
    pub provider_id: String,
    /// The display name.
    pub server_name: String,
    /// Where the provider keeps the grant.
    pub grant_id: String,
    /// Whether the user has it turned on.
    pub enabled: bool,
}

/// The connector connection table.
#[derive(Clone)]
pub struct ConnectionsRepo {
    pool: PgPool,
}

impl ConnectionsRepo {
    /// The connector connection rows.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Every row the user holds here, enabled or not.
    #[tracing::instrument(skip_all, err)]
    pub async fn list(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<ConnectionRow>, Report> {
        let mut transaction = self.pool.begin().await.map_err(Report::new)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await
            .map_err(Report::new)?;
        let rows = sqlx::query!(
            r#"
            SELECT user_id, provider_id, server_name, grant_id, enabled
            FROM connector_connections
            WHERE user_id = $1
            ORDER BY provider_id
            "#,
            user.as_ref(),
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(Report::new)?;

        transaction.commit().await.map_err(Report::new)?;

        rows.into_iter()
            .map(|row| {
                Ok(ConnectionRow {
                    user: parse_user(&row.user_id)?,
                    provider_id: row.provider_id,
                    server_name: row.server_name,
                    grant_id: row.grant_id,
                    enabled: row.enabled,
                })
            })
            .collect()
    }

    /// Every user with an enabled row here under any of `slugs`.
    #[tracing::instrument(skip_all, err)]
    pub async fn holders(&self, slugs: &[&str]) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let mut transaction = self.pool.begin().await.map_err(Report::new)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await
            .map_err(Report::new)?;
        // App distributions can change sharply as providers are added. Use the
        // requested slugs when planning instead of a generic all-app estimate.
        sqlx::query!("SET LOCAL plan_cache_mode = force_custom_plan")
            .execute(&mut *transaction)
            .await
            .map_err(Report::new)?;
        let users = sqlx::query_scalar!(
            r#"
            SELECT DISTINCT user_id
            FROM connector_connections
            WHERE provider_id = ANY($1) AND enabled
            ORDER BY user_id
            "#,
            &slugs,
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(Report::new)?;

        transaction.commit().await.map_err(Report::new)?;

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

    /// Store the app's current grant, preserving its display name and enabling it.
    /// Replacing this pointer never revokes the previous grant.
    #[tracing::instrument(skip_all, fields(app = %row.provider_id), err)]
    pub async fn put(&self, row: &ConnectionRow) -> Result<(), Report> {
        sqlx::query!(
            r#"
            INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id, enabled)
            VALUES ($1, $2, $3, $4, TRUE)
            ON CONFLICT (user_id, provider_id) DO UPDATE
            SET grant_id = EXCLUDED.grant_id, enabled = TRUE, updated_at = NOW()
            "#,
            row.user.as_ref(),
            row.provider_id,
            row.server_name,
            row.grant_id,
        )
        .execute(&self.pool)
        .await
        .map_err(Report::new)?;
        Ok(())
    }

    /// Turn the user's rows under `slugs` on or off. Returns how many rows
    /// changed.
    #[tracing::instrument(skip_all, err)]
    pub async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
        enabled: bool,
    ) -> Result<u64, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let result = sqlx::query!(
            r#"
            UPDATE connector_connections
            SET enabled = $3, updated_at = NOW()
            WHERE user_id = $1 AND provider_id = ANY($2)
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

    /// Rename the user's rows under `slugs`. Returns how many rows changed.
    #[tracing::instrument(skip_all, err)]
    pub async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
        name: &str,
    ) -> Result<u64, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let result = sqlx::query!(
            r#"
            UPDATE connector_connections
            SET server_name = $3, updated_at = NOW()
            WHERE user_id = $1 AND provider_id = ANY($2)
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
    #[tracing::instrument(skip_all, err)]
    pub async fn delete(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
    ) -> Result<(), Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        sqlx::query!(
            r#"
            DELETE FROM connector_connections
            WHERE user_id = $1 AND provider_id = ANY($2)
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
