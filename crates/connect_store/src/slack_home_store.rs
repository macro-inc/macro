//! Postgres for Slack App Homes: agents' tool calls through API connectors,
//! and the disconnect link each Home carries. Queries name their columns so
//! no token or ciphertext column is ever read.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use super::storage;
use connect_api_connectors::domain::{
    SlackHomeStore,
    models::{HomeState, KEPT_CALLS, LinkedConnection, SHOWN_CALLS, ToolCall},
};
use connect_core::domain::Error;

/// One stored tool call.
#[derive(sqlx::FromRow)]
struct ToolCallRow {
    tool: String,
    ok: bool,
    called_at: DateTime<Utc>,
}

impl From<ToolCallRow> for ToolCall {
    fn from(row: ToolCallRow) -> Self {
        Self {
            tool: row.tool,
            ok: row.ok,
            called_at: row.called_at,
        }
    }
}

/// The connection a stored disconnect link belongs to.
#[derive(sqlx::FromRow)]
struct LinkedConnectionRow {
    customer_id: Uuid,
    customer_name: String,
    external_user_id: String,
}

impl From<LinkedConnectionRow> for LinkedConnection {
    fn from(row: LinkedConnectionRow) -> Self {
        Self {
            customer_id: row.customer_id,
            customer_name: row.customer_name,
            external_user_id: row.external_user_id,
        }
    }
}

#[derive(sqlx::FromRow)]
struct ConnectionRow {
    id: Uuid,
    customer_name: String,
    created_at: DateTime<Utc>,
    status: String,
}

#[derive(Clone)]
pub struct PgSlackHomeStore {
    pool: PgPool,
}

impl PgSlackHomeStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Records a tool call on the user's connection to `app_id`, and keeps
    /// only the newest [`KEPT_CALLS`]. No connection, nothing recorded.
    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn record_call(
        &self,
        customer_id: Uuid,
        external_user_id: &str,
        app_id: &str,
        tool: &str,
        ok: bool,
    ) -> Result<(), sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        let connection_id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO tool_calls (connection_id, tool, ok) \
             SELECT id, $4, $5 FROM connections \
             WHERE customer_id = $1 AND external_user_id = $2 AND app_id = $3 \
             RETURNING connection_id",
        )
        .bind(customer_id)
        .bind(external_user_id)
        .bind(app_id)
        .bind(tool)
        .bind(ok)
        .fetch_optional(&mut *transaction)
        .await?;
        if let Some(connection_id) = connection_id {
            sqlx::query(
                "DELETE FROM tool_calls WHERE connection_id = $1 AND id NOT IN ( \
                 SELECT id FROM tool_calls WHERE connection_id = $1 \
                 ORDER BY called_at DESC, id DESC LIMIT $2)",
            )
            .bind(connection_id)
            .bind(KEPT_CALLS)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await
    }

    /// The user's Slack connection and its newest tool calls.
    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn home_state(
        &self,
        customer_id: Uuid,
        external_user_id: &str,
    ) -> Result<Option<HomeState>, sqlx::Error> {
        let Some(connection) = sqlx::query_as::<_, ConnectionRow>(
            "SELECT connections.id, customers.name AS customer_name, \
             connections.created_at, connections.status \
             FROM connections JOIN customers ON customers.id = connections.customer_id \
             WHERE connections.customer_id = $1 AND connections.external_user_id = $2 \
             AND connections.app_id = 'slack'",
        )
        .bind(customer_id)
        .bind(external_user_id)
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let calls = sqlx::query_as::<_, ToolCallRow>(
            "SELECT tool, ok, called_at FROM tool_calls WHERE connection_id = $1 \
             ORDER BY called_at DESC, id DESC LIMIT $2",
        )
        .bind(connection.id)
        .bind(SHOWN_CALLS)
        .fetch_all(&self.pool)
        .await?;
        Ok(Some(HomeState {
            connection_id: connection.id,
            customer_name: connection.customer_name,
            connected_at: connection.created_at,
            needs_reauth: connection.status == "needs_reauth",
            calls: calls.into_iter().map(ToolCall::from).collect(),
        }))
    }

    /// A customer's name, which outlives its users' connections.
    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn customer_name(&self, customer_id: Uuid) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT name FROM customers WHERE id = $1")
            .bind(customer_id)
            .fetch_optional(&self.pool)
            .await
    }

    /// Makes `link_hash` the connection's only disconnect link.
    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn set_link(&self, connection_id: Uuid, link_hash: &[u8; 32]) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO slack_homes (connection_id, disconnect_link_hash) VALUES ($1, $2) \
             ON CONFLICT (connection_id) DO UPDATE \
             SET disconnect_link_hash = excluded.disconnect_link_hash, published_at = now()",
        )
        .bind(connection_id)
        .bind(link_hash.as_slice())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The Slack connection whose current disconnect link hashes to `link_hash`.
    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn linked_connection(
        &self,
        link_hash: &[u8; 32],
    ) -> Result<Option<LinkedConnection>, sqlx::Error> {
        sqlx::query_as::<_, LinkedConnectionRow>(
            "SELECT connections.customer_id, customers.name AS customer_name, \
             connections.external_user_id \
             FROM slack_homes \
             JOIN connections ON connections.id = slack_homes.connection_id \
             JOIN customers ON customers.id = connections.customer_id \
             WHERE slack_homes.disconnect_link_hash = $1",
        )
        .bind(link_hash.as_slice())
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(LinkedConnection::from))
    }
}

#[async_trait::async_trait]
impl SlackHomeStore for PgSlackHomeStore {
    async fn record_call(
        &self,
        customer_id: Uuid,
        external_user_id: &str,
        app_id: &str,
        tool: &str,
        ok: bool,
    ) -> Result<(), Error> {
        PgSlackHomeStore::record_call(self, customer_id, external_user_id, app_id, tool, ok)
            .await
            .map_err(storage)
    }

    async fn home_state(
        &self,
        customer_id: Uuid,
        external_user_id: &str,
    ) -> Result<Option<HomeState>, Error> {
        PgSlackHomeStore::home_state(self, customer_id, external_user_id)
            .await
            .map_err(storage)
    }

    async fn customer_name(&self, customer_id: Uuid) -> Result<Option<String>, Error> {
        PgSlackHomeStore::customer_name(self, customer_id)
            .await
            .map_err(storage)
    }

    async fn set_link(&self, connection_id: Uuid, link_hash: &[u8; 32]) -> Result<(), Error> {
        PgSlackHomeStore::set_link(self, connection_id, link_hash)
            .await
            .map_err(storage)
    }

    async fn linked_connection(
        &self,
        link_hash: &[u8; 32],
    ) -> Result<Option<LinkedConnection>, Error> {
        PgSlackHomeStore::linked_connection(self, link_hash)
            .await
            .map_err(storage)
    }
}

#[cfg(test)]
mod test;
