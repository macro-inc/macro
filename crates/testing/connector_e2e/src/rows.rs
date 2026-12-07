//! The service's own tables (`connector_outbound`'s `migrations/`), read
//! raw: what the ports would hide (sealed bytes, versions, the outbox and the
//! audit log) is what the suite checks.
#![expect(
    clippy::disallowed_methods,
    reason = "runtime queries: the connector database isn't macrodb, so the workspace's \
              offline query cache can't check them"
)]

use connector_core::model::{AuditEntry, ConnectionId, Event, SessionId};
use sqlx::{FromRow, PgPool};

/// Every table the migrations make, for whole-database scans.
pub const TABLES: [&str; 5] = [
    "connections",
    "sessions",
    "oauth_clients",
    "event_outbox",
    "audit_log",
];

/// A `connections` row, as stored.
#[derive(Clone, Debug, FromRow)]
pub struct ConnectionRow {
    /// The connection ID.
    pub id: String,
    /// The Macro user.
    pub user_id: String,
    /// The provider ID.
    pub provider: String,
    /// `active` or `needs_reauth`.
    pub status: String,
    /// The config as JSON text.
    pub config: String,
    /// The credential as the vault sealed it.
    pub sealed: Vec<u8>,
    /// The client that issued the grant.
    pub client_id: Option<String>,
    /// When the token expires.
    pub expires_at: Option<i64>,
    /// Bumped on every credential change.
    pub version: i64,
}

const CONNECTION_COLUMNS: &str = "SELECT id, user_id, provider, status, config::text AS config, \
     sealed, client_id, expires_at, version FROM connections";

/// The row of connection `id`, if stored.
pub async fn connection(pool: &PgPool, id: &ConnectionId) -> Option<ConnectionRow> {
    sqlx::query_as::<_, ConnectionRow>(&format!("{CONNECTION_COLUMNS} WHERE id = $1"))
        .bind(&id.0)
        .fetch_optional(pool)
        .await
        .expect("read a connection row")
}

/// Every connection row, by ID.
pub async fn connections(pool: &PgPool) -> Vec<ConnectionRow> {
    sqlx::query_as::<_, ConnectionRow>(&format!("{CONNECTION_COLUMNS} ORDER BY id"))
        .fetch_all(pool)
        .await
        .expect("read the connection rows")
}

/// Every event in the outbox, in publishing order, decoded from the body
/// the webhook would send.
pub async fn events(pool: &PgPool) -> Vec<Event> {
    sqlx::query_scalar::<_, String>("SELECT body FROM event_outbox ORDER BY seq")
        .fetch_all(pool)
        .await
        .expect("read the outbox")
        .into_iter()
        .map(|body| {
            serde_json::from_str(&body).unwrap_or_else(|e| panic!("an outbox body ({e}): {body}"))
        })
        .collect()
}

#[derive(FromRow)]
struct AuditRow {
    at: i64,
    user_id: String,
    connection_id: String,
    provider: String,
    method: String,
    host: String,
    path: String,
    status: i32,
    agent_id: Option<sqlx::types::Uuid>,
    routine_id: Option<sqlx::types::Uuid>,
    token_id: Option<sqlx::types::Uuid>,
}

/// Every audit entry, in order.
pub async fn audit(pool: &PgPool) -> Vec<AuditEntry> {
    sqlx::query_as::<_, AuditRow>(
        "SELECT at, user_id, connection_id, provider, method, host, path, status, \
                agent_id, routine_id, token_id \
         FROM audit_log ORDER BY seq",
    )
    .fetch_all(pool)
    .await
    .expect("read the audit log")
    .into_iter()
    .map(|r| AuditEntry {
        at: u64::try_from(r.at).expect("a time after the epoch"),
        user: connector_core::model::MacroUserId::try_from(r.user_id).expect("a Macro user ID"),
        connection: ConnectionId(r.connection_id),
        provider: connector_core::model::ProviderId(r.provider),
        method: r.method,
        host: r.host,
        path: r.path,
        status: u16::try_from(r.status).expect("an HTTP status"),
        agent_id: r.agent_id,
        routine_id: r.routine_id,
        token_id: r.token_id,
    })
    .collect()
}

/// A session's outcome column as JSON text (`None` while pending).
pub async fn session_outcome(pool: &PgPool, id: &SessionId) -> Option<String> {
    sqlx::query_scalar::<_, Option<String>>("SELECT outcome::text FROM sessions WHERE id = $1")
        .bind(&id.0)
        .fetch_one(pool)
        .await
        .expect("read a session row")
}

/// How many sessions are stored.
pub async fn session_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar::<_, i64>("SELECT count(*) FROM sessions")
        .fetch_one(pool)
        .await
        .expect("count sessions")
}

/// Every row of `table` as JSON text (`row_to_json`; a `bytea` shows as hex).
pub async fn rows_as_text(pool: &PgPool, table: &str) -> Vec<String> {
    assert!(TABLES.contains(&table), "not a connector table: {table}");
    sqlx::query_scalar::<_, String>(&format!("SELECT row_to_json(t)::text FROM {table} t"))
        .fetch_all(pool)
        .await
        .unwrap_or_else(|e| panic!("read {table}: {e}"))
}

/// Every sealed column's bytes, named: credentials, flow states and DCR
/// client secrets.
pub async fn sealed_columns(pool: &PgPool) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for (what, query) in [
        ("connections.sealed", "SELECT id, sealed FROM connections"),
        ("sessions.state", "SELECT id, state FROM sessions"),
        (
            "oauth_clients.secret",
            "SELECT client_id, secret FROM oauth_clients WHERE secret IS NOT NULL",
        ),
    ] {
        let rows = sqlx::query_as::<_, (String, Vec<u8>)>(query)
            .fetch_all(pool)
            .await
            .unwrap_or_else(|e| panic!("read {what}: {e}"));
        out.extend(
            rows.into_iter()
                .map(|(id, bytes)| (format!("{what} of {id}"), bytes)),
        );
    }
    out
}

/// Empties every table (between seeds that share one database).
pub async fn truncate(pool: &PgPool) {
    sqlx::query(&format!("TRUNCATE {}", TABLES.join(", ")))
        .execute(pool)
        .await
        .expect("truncate the connector tables");
}

/// Plants `text` in a stored connection's config (to prove the scans read
/// the database).
pub async fn plant_in_config(pool: &PgPool, id: &ConnectionId, text: &str) {
    sqlx::query(
        "UPDATE connections SET config = jsonb_build_object('planted', $2::text) WHERE id = $1",
    )
    .bind(&id.0)
    .bind(text)
    .execute(pool)
    .await
    .expect("plant a value");
}

/// Overwrites a stored connection's sealed credential with `bytes` (to prove
/// the scans read sealed columns byte by byte).
pub async fn plant_in_sealed(pool: &PgPool, id: &ConnectionId, bytes: &[u8]) {
    sqlx::query("UPDATE connections SET sealed = $2 WHERE id = $1")
        .bind(&id.0)
        .bind(bytes)
        .execute(pool)
        .await
        .expect("plant bytes");
}
