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

#[cfg(test)]
mod test;

/// The `tracing` target of the event each record emits: deployments route it
/// to the audit log group of its own (FireLens matches `^connector\.audit$`).
pub const AUDIT_TARGET: &str = "connector.audit";

/// The audit event: IDs only, never the user (a Macro user ID is an email),
/// the path, tokens or bodies.
fn emit(entry: &AuditEntry) {
    tracing::info!(
        target: AUDIT_TARGET,
        connection_id = %entry.connection.0,
        provider = %entry.provider.0,
        action = "call",
        status = entry.status,
        outcome = outcome(entry.status),
        jti = entry.token_id.as_ref().map(display),
        agent_id = entry.agent_id.as_ref().map(display),
        routine_id = entry.routine_id.as_ref().map(display),
        "connector audit"
    );
}

/// The class of the vendor's answer.
fn outcome(status: u16) -> &'static str {
    match status {
        100..=399 => "ok",
        400..=499 => "client_error",
        _ => "server_error",
    }
}

/// One row per proxied call: who called what and the status, never bodies or
/// tokens, plus an [`AUDIT_TARGET`] event naming it by IDs. `record` can't
/// fail the call it describes (the port returns nothing), so a write that
/// fails is logged by kind and dropped.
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
        // First, so the call is on record even when the row can't be written.
        emit(&entry);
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
