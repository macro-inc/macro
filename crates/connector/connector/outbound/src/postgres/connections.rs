//! `ConnectionRepo` on the `connections` table.
#![expect(
    clippy::disallowed_methods,
    reason = "runtime queries: the connector database isn't macrodb, so the workspace's \
              offline query cache can't check them; the contract suite runs each one"
)]

use std::collections::BTreeMap;

use async_trait::async_trait;
use connector_core::model::{
    Account, AccountId, ClientId, Connection, ConnectionConfig, ConnectionId, Error, MacroUserId,
    ProviderId, Result, Scope, Sealed, Status, StoredConnection,
};
use connector_core::ports::outbound::ConnectionRepo;
use sqlx::PgPool;
use sqlx::types::Json;

use super::{bound_secs, corrupt, db_error, db_limit, from_db_secs, to_db_secs, user_from_db};

/// A new row's version (`upsert` ignores the caller's).
const FIRST_VERSION: i64 = 1;

const ACTIVE: &str = "active";
const NEEDS_REAUTH: &str = "needs_reauth";

/// Connections in Postgres. Stores the sealed credential exactly as the
/// `Vault` sealed it.
#[derive(Clone)]
pub struct PgConnectionRepo {
    pool: PgPool,
}

impl PgConnectionRepo {
    /// A repo on the connector database (migrated with [`super::MIGRATOR`]).
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn status_to_db(status: Status) -> &'static str {
    match status {
        Status::Active => ACTIVE,
        Status::NeedsReauth => NEEDS_REAUTH,
    }
}

fn status_from_db(op: &'static str, s: &str) -> Result<Status> {
    match s {
        ACTIVE => Ok(Status::Active),
        NEEDS_REAUTH => Ok(Status::NeedsReauth),
        _ => Err(corrupt(op, "status")),
    }
}

fn scopes_to_db(scopes: &[Scope]) -> Vec<String> {
    scopes.iter().map(|s| s.0.clone()).collect()
}

fn scopes_from_db(scopes: Vec<String>) -> Vec<Scope> {
    scopes.into_iter().map(Scope).collect()
}

#[derive(sqlx::FromRow)]
struct ConnectionRow {
    id: String,
    user_id: String,
    provider: String,
    account_id: String,
    account_label: String,
    scopes: Vec<String>,
    status: String,
}

impl ConnectionRow {
    fn into_connection(self, op: &'static str) -> Result<Connection> {
        Ok(Connection {
            id: ConnectionId(self.id),
            user: user_from_db(op, self.user_id)?,
            provider: ProviderId(self.provider),
            account: Account {
                id: AccountId(self.account_id),
                label: self.account_label,
            },
            scopes: scopes_from_db(self.scopes),
            status: status_from_db(op, &self.status)?,
        })
    }
}

#[derive(sqlx::FromRow)]
struct StoredRow {
    #[sqlx(flatten)]
    connection: ConnectionRow,
    config: Json<BTreeMap<String, String>>,
    sealed: Vec<u8>,
    client_id: Option<String>,
    expires_at: Option<i64>,
    issued_at: Option<i64>,
    version: i64,
}

impl StoredRow {
    fn into_stored(self, op: &'static str) -> Result<StoredConnection> {
        Ok(StoredConnection {
            connection: self.connection.into_connection(op)?,
            config: ConnectionConfig(self.config.0),
            sealed: Sealed(self.sealed),
            client: self.client_id.map(ClientId),
            expires_at: self.expires_at.map(|at| from_db_secs(op, at)).transpose()?,
            issued_at: self.issued_at.map(|at| from_db_secs(op, at)).transpose()?,
            version: u64::try_from(self.version).map_err(|_| corrupt(op, "version"))?,
        })
    }
}

const CONNECTION_COLUMNS: &str = "id, user_id, provider, account_id, account_label, scopes, status";

#[async_trait]
impl ConnectionRepo for PgConnectionRepo {
    #[tracing::instrument(name = "connector.connections.get", skip_all, fields(connection_id = %id.0), err)]
    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<StoredConnection> {
        const OP: &str = "connections.get";
        let row: Option<StoredRow> = sqlx::query_as(&format!(
            "SELECT {CONNECTION_COLUMNS}, config, sealed, client_id, expires_at, issued_at, version \
             FROM connections WHERE id = $1 AND user_id = $2"
        ))
        .bind(&id.0)
        .bind(user.as_ref())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        row.ok_or(Error::NotFound)?.into_stored(OP)
    }

    #[tracing::instrument(name = "connector.connections.list", skip_all, fields(count = tracing::field::Empty), err)]
    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>> {
        const OP: &str = "connections.list";
        let rows: Vec<ConnectionRow> = sqlx::query_as(&format!(
            "SELECT {CONNECTION_COLUMNS} FROM connections WHERE user_id = $1 ORDER BY id"
        ))
        .bind(user.as_ref())
        .fetch_all(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        tracing::Span::current().record("count", rows.len());
        rows.into_iter().map(|r| r.into_connection(OP)).collect()
    }

    #[tracing::instrument(
        name = "connector.connections.upsert",
        skip_all,
        fields(
            connection_id = %row.connection.id.0,
            provider = %row.connection.provider.0,
            stored_connection_id = tracing::field::Empty,
            version = tracing::field::Empty,
        ),
        err
    )]
    async fn upsert(&self, row: StoredConnection) -> Result<StoredConnection> {
        const OP: &str = "connections.upsert";
        let expires_at = row.expires_at.map(to_db_secs).transpose()?;
        let issued_at = row.issued_at.map(to_db_secs).transpose()?;
        let c = &row.connection;
        // A clash on `id` alone (another account's row) isn't the conflict
        // target, so it raises a unique violation and changes nothing.
        let (id, version): (String, i64) = sqlx::query_as(
            "INSERT INTO connections \
               (id, user_id, provider, account_id, account_label, scopes, status, config, \
                sealed, client_id, expires_at, issued_at, version) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) \
             ON CONFLICT (user_id, provider, account_id) DO UPDATE SET \
               account_label = EXCLUDED.account_label, \
               scopes = EXCLUDED.scopes, \
               status = EXCLUDED.status, \
               config = EXCLUDED.config, \
               sealed = EXCLUDED.sealed, \
               client_id = EXCLUDED.client_id, \
               expires_at = EXCLUDED.expires_at, \
               issued_at = EXCLUDED.issued_at, \
               version = connections.version + 1, \
               updated_at = now() \
             RETURNING id, version",
        )
        .bind(&c.id.0)
        .bind(c.user.as_ref())
        .bind(&c.provider.0)
        .bind(&c.account.id.0)
        .bind(&c.account.label)
        .bind(scopes_to_db(&c.scopes))
        .bind(status_to_db(c.status))
        .bind(Json(&row.config.0))
        .bind(&row.sealed.0)
        .bind(row.client.as_ref().map(|c| c.0.as_str()))
        .bind(expires_at)
        .bind(issued_at)
        .bind(FIRST_VERSION)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        let span = tracing::Span::current();
        span.record("stored_connection_id", id.as_str());
        span.record("version", version);
        let mut stored = row;
        stored.connection.id = ConnectionId(id);
        stored.version = u64::try_from(version).map_err(|_| corrupt(OP, "version"))?;
        Ok(stored)
    }

    #[tracing::instrument(
        name = "connector.connections.swap_sealed",
        skip_all,
        fields(connection_id = %id.0, version, swapped = tracing::field::Empty),
        err
    )]
    async fn swap_sealed(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        version: u64,
        sealed: Sealed,
        expires_at: Option<u64>,
        issued_at: Option<u64>,
    ) -> Result<bool> {
        const OP: &str = "connections.swap_sealed";
        let Ok(version) = i64::try_from(version) else {
            // No row is at a version past i64::MAX.
            return Ok(false);
        };
        let expires_at = expires_at.map(to_db_secs).transpose()?;
        let issued_at = issued_at.map(to_db_secs).transpose()?;
        let done = sqlx::query(
            "UPDATE connections \
             SET sealed = $4, expires_at = $5, issued_at = $6, version = version + 1, \
                 updated_at = now() \
             WHERE id = $1 AND user_id = $2 AND version = $3",
        )
        .bind(&id.0)
        .bind(user.as_ref())
        .bind(version)
        .bind(&sealed.0)
        .bind(expires_at)
        .bind(issued_at)
        .execute(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        let swapped = done.rows_affected() == 1;
        tracing::Span::current().record("swapped", swapped);
        Ok(swapped)
    }

    #[tracing::instrument(name = "connector.connections.set_status", skip_all, fields(connection_id = %id.0, status = ?status), err)]
    async fn set_status(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        status: Status,
    ) -> Result<()> {
        const OP: &str = "connections.set_status";
        // Not a credential change, so the version stays.
        let done = sqlx::query(
            "UPDATE connections SET status = $3, updated_at = now() \
             WHERE id = $1 AND user_id = $2",
        )
        .bind(&id.0)
        .bind(user.as_ref())
        .bind(status_to_db(status))
        .execute(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        if done.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    #[tracing::instrument(name = "connector.connections.delete", skip_all, fields(connection_id = %id.0), err)]
    async fn delete(&self, user: &MacroUserId, id: &ConnectionId) -> Result<()> {
        const OP: &str = "connections.delete";
        let done = sqlx::query("DELETE FROM connections WHERE id = $1 AND user_id = $2")
            .bind(&id.0)
            .bind(user.as_ref())
            .execute(&self.pool)
            .await
            .map_err(|e| db_error(OP, e))?;
        if done.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    #[tracing::instrument(name = "connector.connections.expiring", skip_all, fields(before, limit, count = tracing::field::Empty), err)]
    async fn expiring(
        &self,
        before: u64,
        limit: usize,
    ) -> Result<Vec<(MacroUserId, ConnectionId)>> {
        const OP: &str = "connections.expiring";
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT user_id, id FROM connections \
             WHERE status = 'active' AND expires_at IS NOT NULL AND expires_at < $1 \
             ORDER BY expires_at, id LIMIT $2",
        )
        .bind(bound_secs(before))
        .bind(db_limit(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        tracing::Span::current().record("count", rows.len());
        rows.into_iter()
            .map(|(user, id)| Ok((user_from_db(OP, user)?, ConnectionId(id))))
            .collect()
    }
}
