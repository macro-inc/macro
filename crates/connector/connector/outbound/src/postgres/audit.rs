//! `Audit` on the `audit_log` table.
#![expect(
    clippy::disallowed_methods,
    reason = "runtime queries: the connector database isn't macrodb, so the workspace's \
              offline query cache can't check them; the contract suite runs each one"
)]

use async_trait::async_trait;
use connector_core::model::AuditEntry;
use connector_core::ports::outbound::Audit;
use sqlx::PgPool;

use super::log_db_error;

/// One row per proxied call: who called what and the status, never bodies or
/// tokens. `record` can't fail the call it describes (the port returns
/// nothing), so a write that fails is logged by kind and dropped.
#[derive(Clone)]
pub struct PgAudit {
    pool: PgPool,
}

impl PgAudit {
    /// An audit log on the connector database (migrated with [`super::MIGRATOR`]).
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl Audit for PgAudit {
    #[tracing::instrument(
        name = "connector.audit.record",
        skip_all,
        fields(connection_id = %entry.connection.0, provider = %entry.provider.0, status = entry.status)
    )]
    async fn record(&self, entry: AuditEntry) {
        const OP: &str = "audit.record";
        let Ok(at) = i64::try_from(entry.at) else {
            tracing::error!(op = OP, kind = "time_out_of_range", "audit entry dropped");
            return;
        };
        let _ = sqlx::query(
            "INSERT INTO audit_log \
               (id, at, user_id, connection_id, provider, method, host, path, status, \
                agent_id, routine_id, token_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(macro_uuid::generate_uuid_v7())
        .bind(at)
        .bind(entry.user.as_ref())
        .bind(&entry.connection.0)
        .bind(&entry.provider.0)
        .bind(&entry.method)
        .bind(&entry.host)
        .bind(&entry.path)
        .bind(i32::from(entry.status))
        .bind(entry.agent_id)
        .bind(entry.routine_id)
        .bind(entry.token_id)
        .execute(&self.pool)
        .await
        .inspect_err(|e| log_db_error(OP, e));
    }
}
