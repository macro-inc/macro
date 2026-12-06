//! Postgres for the connect funnel (`domain::funnel`): its steps, and the
//! attempts a report reads back.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::{PostgresRepository, storage};
use connect_connections::domain::funnel::{FunnelEvent, FunnelRow};
use connect_core::domain::Error;

/// The most rows one report reads. Far past what a window of attempts at one
/// app records; a cap so a careless window can't read the table.
const MAX_ROWS: i64 = 50_000;

#[derive(sqlx::FromRow)]
struct Row {
    attempt: String,
    customer_id: Uuid,
    external_user_id: String,
    step: String,
    detail: Option<String>,
    workspace_id: Option<String>,
    connection_id: Option<Uuid>,
    at: DateTime<Utc>,
    connected_now: bool,
}

#[expect(
    clippy::disallowed_methods,
    reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
)]
impl PostgresRepository {
    pub(super) async fn insert_funnel_event(&self, event: &FunnelEvent<'_>) -> Result<(), Error> {
        sqlx::query(
            "INSERT INTO funnel_events \
             (attempt, customer_id, external_user_id, app_id, step, detail, workspace_id, connection_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(event.attempt)
        .bind(event.customer_id)
        .bind(event.user_id)
        .bind(event.app_id)
        .bind(event.step.as_str())
        .bind(event.detail)
        .bind(event.workspace_id)
        .bind(event.connection_id)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(())
    }

    pub(super) async fn insert_first_tool_call(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        detail: &str,
    ) -> Result<(), Error> {
        sqlx::query(
            "INSERT INTO funnel_events \
             (attempt, customer_id, external_user_id, app_id, step, detail, workspace_id, connection_id) \
             SELECT installed.attempt, c.customer_id, c.external_user_id, c.app_id, \
             'first_tool_call', $4, installed.workspace_id, c.id \
             FROM connections c \
             JOIN LATERAL ( \
                 SELECT attempt, workspace_id FROM funnel_events e \
                 WHERE e.connection_id = c.id AND e.step = 'installed' \
                 ORDER BY e.at DESC, e.id DESC LIMIT 1 \
             ) installed ON true \
             WHERE c.customer_id = $1 AND c.external_user_id = $2 AND c.app_id = $3 \
             ON CONFLICT (attempt) WHERE step = 'first_tool_call' DO NOTHING",
        )
        .bind(customer_id)
        .bind(user_id)
        .bind(app_id)
        .bind(detail)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(())
    }

    pub(super) async fn select_funnel_rows(
        &self,
        app_id: &str,
        customer_id: Option<Uuid>,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<FunnelRow>, Error> {
        let rows = sqlx::query_as::<_, Row>(
            "WITH attempts AS ( \
                 SELECT attempt FROM funnel_events \
                 WHERE app_id = $1 AND ($2::uuid IS NULL OR customer_id = $2) \
                 GROUP BY attempt HAVING min(at) >= $3 AND min(at) < $4 \
             ) \
             SELECT e.attempt, e.customer_id, e.external_user_id, e.step, e.detail, \
             e.workspace_id, e.connection_id, e.at, \
             EXISTS (SELECT 1 FROM connections c \
                 WHERE c.id = e.connection_id AND c.status = 'active') AS connected_now \
             FROM funnel_events e JOIN attempts USING (attempt) \
             WHERE e.app_id = $1 \
             ORDER BY e.at, e.id LIMIT $5",
        )
        .bind(app_id)
        .bind(customer_id)
        .bind(from)
        .bind(to)
        .bind(MAX_ROWS)
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        Ok(rows
            .into_iter()
            .map(|row| FunnelRow {
                attempt: row.attempt,
                customer_id: row.customer_id,
                external_user_id: row.external_user_id,
                step: row.step,
                detail: row.detail,
                workspace_id: row.workspace_id,
                connection_id: row.connection_id,
                at: row.at,
                connected_now: row.connected_now,
            })
            .collect())
    }
}
