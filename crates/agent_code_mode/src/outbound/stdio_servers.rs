//! Each agent teammate's local stdio servers, in `team_agent_stdio_servers`;
//! removing the teammate cascades.
use crate::domain::CodeModeError;
use crate::domain::teammate_apps::{StdioCatalogEntry, StdioServer, StdioServerName, StdioServers};
use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

#[cfg(test)]
mod test;

/// PostgreSQL implementation of [`StdioServers`].
pub struct PgStdioServers(PgPool);

impl PgStdioServers {
    /// Use the application's MacroDB pool.
    pub fn new(pool: PgPool) -> Self {
        Self(pool)
    }
}

fn storage(error: sqlx::Error) -> CodeModeError {
    CodeModeError::Storage(rootcause::report!(error).into())
}

/// A stored row, whose name the catalog validated when it was reported.
fn server(name: String, description: String, enabled: bool) -> Result<StdioServer, CodeModeError> {
    let name = StdioServerName::try_new(name)
        .map_err(|error| CodeModeError::Storage(rootcause::report!(error).into()))?;
    Ok(StdioServer {
        name,
        description,
        enabled,
    })
}

#[async_trait]
impl StdioServers for PgStdioServers {
    async fn list(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<Vec<StdioServer>, CodeModeError> {
        let rows = sqlx::query!(
            r#"SELECT name, description, enabled
               FROM team_agent_stdio_servers
               WHERE agent_user_id = $1
               ORDER BY name"#,
            agent.as_ref(),
        )
        .fetch_all(&self.0)
        .await
        .map_err(storage)?;

        rows.into_iter()
            .map(|row| server(row.name, row.description, row.enabled))
            .collect()
    }

    async fn report(
        &self,
        agent: &MacroUserIdStr<'static>,
        catalog: &[StdioCatalogEntry],
    ) -> Result<Vec<StdioServer>, CodeModeError> {
        let names: Vec<String> = catalog
            .iter()
            .map(|entry| entry.name.as_ref().to_owned())
            .collect();
        let descriptions: Vec<String> = catalog
            .iter()
            .map(|entry| entry.description.clone())
            .collect();

        // One transaction, so a concurrent read never sees the catalog half
        // replaced, and an owner's setting on a server that stays is kept.
        // A lock on the teammate's catalog for the transaction comes first,
        // so two reports take turns instead of deadlocking.
        let mut transaction = self.0.begin().await.map_err(storage)?;
        sqlx::query!(
            r#"SELECT 1 AS "locked!" FROM pg_advisory_xact_lock(hashtextextended('team_agent_stdio_servers:' || $1, 0))"#,
            agent.as_ref(),
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(storage)?;
        sqlx::query!(
            r#"DELETE FROM team_agent_stdio_servers
               WHERE agent_user_id = $1 AND NOT (name = ANY($2::text[]))"#,
            agent.as_ref(),
            &names,
        )
        .execute(&mut *transaction)
        .await
        .map_err(storage)?;
        sqlx::query!(
            r#"INSERT INTO team_agent_stdio_servers (agent_user_id, name, description)
               SELECT $1, catalog.name, catalog.description
               FROM UNNEST($2::text[], $3::text[]) AS catalog (name, description)
               ON CONFLICT (agent_user_id, name)
               DO UPDATE SET
                   description = EXCLUDED.description,
                   enabled = team_agent_stdio_servers.enabled
                       AND team_agent_stdio_servers.description = EXCLUDED.description"#,
            agent.as_ref(),
            &names,
            &descriptions,
        )
        .execute(&mut *transaction)
        .await
        .map_err(storage)?;
        transaction.commit().await.map_err(storage)?;

        self.list(agent).await
    }

    async fn set_enabled(
        &self,
        agent: &MacroUserIdStr<'static>,
        name: &StdioServerName,
        enabled: bool,
    ) -> Result<bool, CodeModeError> {
        let updated = sqlx::query!(
            r#"UPDATE team_agent_stdio_servers
               SET enabled = $3
               WHERE agent_user_id = $1 AND name = $2"#,
            agent.as_ref(),
            name.as_ref(),
            enabled,
        )
        .execute(&self.0)
        .await
        .map_err(storage)?;

        Ok(updated.rows_affected() == 1)
    }
}
