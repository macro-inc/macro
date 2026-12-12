//! The Pipedream rows of `pipedream_mcp_connections` (`provider =
//! 'pipedream'`).
//!
//! Rows are keyed by `(user_id, app_slug)` and told apart by `provider`;
//! this repository reads and changes only Pipedream's, never the rows the
//! original Macro Connect left (`provider = 'connect'`). Nothing inserts
//! rows any more: Pipedream takes no new connections.

use integrations_outbound::parse_user;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use sqlx::PgPool;

#[cfg(test)]
mod test;

/// The value stored in `pipedream_mcp_connections.provider` for Pipedream.
const PROVIDER: &str = "pipedream";

/// One row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PipedreamRow {
    /// The user holding it.
    pub user: MacroUserIdStr<'static>,
    /// The Pipedream slug it is stored under, e.g. `slack_v2`.
    pub app_slug: String,
    /// The integration it is to, as the table records it (a legacy
    /// product's slug records the product's integration).
    pub integration_id: String,
    /// The display name.
    pub server_name: String,
    /// The Pipedream account holding the grant (`apn_...`).
    pub account_id: String,
    /// Whether the user has it turned on.
    pub enabled: bool,
}

/// The Pipedream rows of `pipedream_mcp_connections`.
#[derive(Clone)]
pub struct PipedreamRepo {
    pool: PgPool,
}

impl PipedreamRepo {
    /// The rows in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Every row the user holds, enabled or not.
    #[tracing::instrument(name = "pipedream.list", skip_all, err)]
    pub async fn list(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<PipedreamRow>, Report> {
        let rows = sqlx::query!(
            r#"
            SELECT user_id, app_slug, integration_id, server_name, account_id, enabled
            FROM pipedream_mcp_connections
            WHERE user_id = $1 AND provider = $2
            ORDER BY app_slug
            "#,
            user.as_ref(),
            PROVIDER,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(Report::new)?;

        rows.into_iter()
            .map(|row| {
                Ok(PipedreamRow {
                    user: parse_user(&row.user_id)?,
                    app_slug: row.app_slug,
                    integration_id: row.integration_id,
                    server_name: row.server_name,
                    account_id: row.account_id,
                    enabled: row.enabled,
                })
            })
            .collect()
    }

    /// Turn the user's rows under `slugs` on or off. Returns how many rows
    /// changed.
    #[tracing::instrument(name = "pipedream.set_enabled", skip_all, err)]
    pub async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
        enabled: bool,
    ) -> Result<u64, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let result = sqlx::query!(
            r#"
            UPDATE pipedream_mcp_connections
            SET enabled = $3, updated_at = NOW()
            WHERE user_id = $1 AND app_slug = ANY($2) AND provider = $4
            "#,
            user.as_ref(),
            &slugs,
            enabled,
            PROVIDER,
        )
        .execute(&self.pool)
        .await
        .map_err(Report::new)?;

        Ok(result.rows_affected())
    }

    /// Rename the user's rows under `slugs`. Returns how many rows changed.
    #[tracing::instrument(name = "pipedream.rename", skip_all, err)]
    pub async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
        name: &str,
    ) -> Result<u64, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let result = sqlx::query!(
            r#"
            UPDATE pipedream_mcp_connections
            SET server_name = $3, updated_at = NOW()
            WHERE user_id = $1 AND app_slug = ANY($2) AND provider = $4
            "#,
            user.as_ref(),
            &slugs,
            name,
            PROVIDER,
        )
        .execute(&self.pool)
        .await
        .map_err(Report::new)?;

        Ok(result.rows_affected())
    }

    /// Delete the user's rows under `slugs`.
    #[tracing::instrument(name = "pipedream.delete", skip_all, err)]
    pub async fn delete(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
    ) -> Result<(), Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        sqlx::query!(
            r#"
            DELETE FROM pipedream_mcp_connections
            WHERE user_id = $1 AND app_slug = ANY($2) AND provider = $3
            "#,
            user.as_ref(),
            &slugs,
            PROVIDER,
        )
        .execute(&self.pool)
        .await
        .map_err(Report::new)?;

        Ok(())
    }
}
