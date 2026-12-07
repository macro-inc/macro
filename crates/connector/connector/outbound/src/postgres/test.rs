#![expect(
    clippy::disallowed_methods,
    reason = "tests read the connector database's raw rows with runtime queries"
)]

//! The testkit's contract suites on the Postgres adapters, on a real
//! Postgres (`#[sqlx::test]` makes a fresh database per test and applies
//! `migrations/`), plus what the suites can't see: secrets at rest and the
//! lock across connections.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use connector_core::model::{
    AuditEntry, ClientAuth, ClientId, ConnectTarget, Error, FlowState, OAuthClient, ProviderId,
    Result, Secret, SessionId, SessionOutcome, StoredSession,
};
use connector_core::ports::outbound::{ClientRegistry, RefreshLock, SessionRepo};
use connector_testkit::contracts;
use sha2::{Digest, Sha256};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::types::Uuid;
use sqlx::{Connection, PgConnection, PgPool};
use url::Url;

use super::{PgAudit, PgClientRegistry, PgConnectionRepo, PgRefreshLock, PgSessionRepo};
use crate::seal::Sealer;

fn user(email: &str) -> connector_core::model::MacroUserId {
    connector_core::model::MacroUserId::try_from_email(email).expect("a valid email")
}

/// A test-only sealer: a SHA-256 keystream XOR plus a SHA-256 tag over the
/// associated data and ciphertext. Not the production AES-GCM one (that is
/// `seal.rs`'s builder's); enough to prove what the repos store and that
/// they bind the associated data.
pub(crate) struct TestSealer;

const TAG_LEN: usize = 32;

/// The keystream doesn't depend on the associated data (so a wrong one is
/// caught by the tag, not by garbage); the tag binds it.
fn keystream(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut block = 0u64;
    while out.len() < len {
        let mut h = Sha256::new();
        h.update(b"test-sealer-key");
        h.update(block.to_be_bytes());
        out.extend_from_slice(&h.finalize());
        block += 1;
    }
    out.truncate(len);
    out
}

fn tag(aad: &[u8], ciphertext: &[u8]) -> [u8; TAG_LEN] {
    let mut h = Sha256::new();
    h.update(b"test-sealer-tag");
    h.update((aad.len() as u64).to_be_bytes());
    h.update(aad);
    h.update(ciphertext);
    h.finalize().into()
}

#[async_trait]
impl Sealer for TestSealer {
    async fn seal(&self, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut out: Vec<u8> = plaintext
            .iter()
            .zip(keystream(plaintext.len()))
            .map(|(p, k)| p ^ k)
            .collect();
        let t = tag(aad, &out);
        out.extend_from_slice(&t);
        Ok(out)
    }

    async fn open(&self, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
        let split = sealed
            .len()
            .checked_sub(TAG_LEN)
            .ok_or(Error::Unavailable)?;
        let (ciphertext, t) = sealed.split_at(split);
        if tag(aad, ciphertext) != t {
            return Err(Error::Unavailable);
        }
        Ok(ciphertext
            .iter()
            .zip(keystream(ciphertext.len()))
            .map(|(c, k)| c ^ k)
            .collect())
    }
}

fn sealer() -> Arc<dyn Sealer> {
    Arc::new(TestSealer)
}

/// Runs `read` on a fresh connection to the test database, from a sync
/// context: the `events` and `audit` suites read back through a plain `Fn`,
/// so this blocks on its own runtime on another thread.
pub(crate) fn read_back<T, F, Fut>(opts: &PgConnectOptions, read: F) -> T
where
    T: Send,
    F: FnOnce(PgConnection) -> Fut + Send,
    Fut: std::future::Future<Output = T>,
{
    std::thread::scope(|s| {
        s.spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime")
                .block_on(async {
                    let conn = PgConnection::connect_with(opts)
                        .await
                        .expect("a connection to the test database");
                    read(conn).await
                })
        })
        .join()
        .expect("the reader thread")
    })
}

// ---------- Contract suites ----------

#[sqlx::test(migrator = "super::MIGRATOR")]
async fn connection_repo(pool: PgPool) {
    contracts::connection_repo(&PgConnectionRepo::new(pool)).await;
}

#[sqlx::test(migrator = "super::MIGRATOR")]
async fn session_repo(pool: PgPool) {
    contracts::session_repo(&PgSessionRepo::new(pool, sealer())).await;
}

#[sqlx::test(migrator = "super::MIGRATOR")]
async fn client_registry(pool: PgPool) {
    let registry = PgClientRegistry::new(pool, sealer());
    contracts::client_registry_with_replace(&registry, async |issuer, client| {
        registry
            .replace(&issuer, client)
            .await
            .expect("replace a client");
    })
    .await;
}

#[sqlx::test(migrator = "super::MIGRATOR")]
async fn client_registry_without_replace(pool: PgPool) {
    contracts::client_registry(&PgClientRegistry::new(pool, sealer())).await;
}

/// The lock suite holds up to nine connections at once (eight waiters and a
/// holder), more than `sqlx::test`'s default pool of five.
#[sqlx::test(migrator = "super::MIGRATOR")]
async fn refresh_lock(pool_opts: PgPoolOptions, opts: PgConnectOptions) {
    let pool = pool_opts
        .max_connections(16)
        .connect_with(opts)
        .await
        .expect("a pool");
    contracts::refresh_lock(Arc::new(PgRefreshLock::new(pool))).await;
}

#[sqlx::test(migrator = "super::MIGRATOR")]
async fn audit(pool_opts: PgPoolOptions, opts: PgConnectOptions) {
    let pool = pool_opts.connect_with(opts.clone()).await.expect("a pool");
    let audit = PgAudit::new(pool);
    let recorded = || {
        read_back(&opts, async |mut conn| {
            type Row = (
                i64,
                String,
                String,
                String,
                String,
                String,
                String,
                i32,
                Option<Uuid>,
                Option<Uuid>,
                Option<Uuid>,
            );
            let rows: Vec<Row> = sqlx::query_as(
                "SELECT at, user_id, connection_id, provider, method, host, path, status, \
                        agent_id, routine_id, token_id \
                 FROM audit_log ORDER BY seq",
            )
            .fetch_all(&mut conn)
            .await
            .expect("read the audit log");
            rows.into_iter()
                .map(
                    |(
                        at,
                        user_id,
                        connection,
                        provider,
                        method,
                        host,
                        path,
                        status,
                        agent_id,
                        routine_id,
                        token_id,
                    )| AuditEntry {
                        at: at.try_into().expect("a positive time"),
                        user: connector_core::model::MacroUserId::try_from(user_id)
                            .expect("a stored user"),
                        connection: connector_core::model::ConnectionId(connection),
                        provider: ProviderId(provider),
                        method,
                        host,
                        path,
                        status: status.try_into().expect("an HTTP status"),
                        agent_id,
                        routine_id,
                        token_id,
                    },
                )
                .collect()
        })
    };
    contracts::audit(&audit, &recorded).await;
}

// ---------- Secrets at rest ----------

/// Every row of `table` as JSON text (bytea shows as `\x` hex), to search for
/// a plaintext in any column.
async fn table_text(pool: &PgPool, table: &str) -> String {
    let rows: Vec<String> =
        sqlx::query_scalar(&format!("SELECT row_to_json(t)::text FROM {table} t"))
            .fetch_all(pool)
            .await
            .expect("read the table");
    rows.join("\n")
}

fn assert_absent(haystack: &str, plaintext: &[u8], what: &str) {
    let text = String::from_utf8_lossy(plaintext);
    assert!(
        !haystack.contains(text.as_ref()),
        "{what} is stored in plaintext"
    );
    assert!(
        !haystack.contains(&hex::encode(plaintext)),
        "{what} is stored in plaintext (as hex bytea)"
    );
}

fn session(id: &str, state: &[u8]) -> StoredSession {
    StoredSession {
        id: SessionId(id.into()),
        user: user("rest-alice@example.com"),
        target: ConnectTarget::Provider(ProviderId("acme".into())),
        scopes: Vec::new(),
        callback_url: Url::parse("https://app.example.com/done").expect("a URL"),
        state: FlowState(state.to_vec()),
        expires_at: 4_000_000_000,
        outcome: SessionOutcome::Pending,
    }
}

#[sqlx::test(migrator = "super::MIGRATOR")]
async fn flow_state_is_sealed_and_bound_to_its_session(pool: PgPool) {
    let repo = PgSessionRepo::new(pool.clone(), sealer());
    let state = b"pkce_verifier=4f9c1e-plaintext-verifier;state=7d2a";
    repo.create(session("sess_rest_1", state))
        .await
        .expect("create");
    repo.set_state(
        &SessionId("sess_rest_1".into()),
        FlowState(b"second-plaintext-state-9e1b".to_vec()),
    )
    .await
    .expect("set_state");
    repo.create(session("sess_rest_2", b"other-session-state"))
        .await
        .expect("create");

    let rows = table_text(&pool, "sessions").await;
    assert_absent(
        &rows,
        b"second-plaintext-state-9e1b",
        "a session's flow state",
    );
    assert_absent(&rows, b"other-session-state", "a session's flow state");
    assert_absent(&rows, state, "a session's first flow state");

    // A sealed state copied onto another session doesn't open there.
    sqlx::query(
        "UPDATE sessions SET state = (SELECT state FROM sessions WHERE id = 'sess_rest_1') \
         WHERE id = 'sess_rest_2'",
    )
    .execute(&pool)
    .await
    .expect("copy the sealed state");
    let copied = repo.pending(&SessionId("sess_rest_2".into())).await;
    assert!(
        matches!(copied, Err(Error::Unavailable)),
        "a state sealed for another session must not open, got {copied:?}"
    );
    let own = repo
        .pending(&SessionId("sess_rest_1".into()))
        .await
        .expect("pending");
    assert_eq!(own.state.0, b"second-plaintext-state-9e1b");
}

/// Finishing a session clears its sealed flow state (here expired or failed;
/// connected is the same statement): a grant parked for confirmation must
/// not stay in the table until the row is purged.
#[sqlx::test(migrator = "super::MIGRATOR")]
async fn finishing_a_session_clears_its_flow_state(pool: PgPool) {
    let repo = PgSessionRepo::new(pool.clone(), sealer());
    let outcomes = [
        ("sess_clear_expired", SessionOutcome::Expired),
        (
            "sess_clear_failed",
            SessionOutcome::Failed {
                reason: "declined".into(),
            },
        ),
    ];
    for (id, outcome) in outcomes {
        repo.create(session(id, b"parked-grant-credential"))
            .await
            .expect("create");
        let id = SessionId(id.into());
        repo.finish(&id, outcome).await.expect("finish");

        let state: Vec<u8> = sqlx::query_scalar("SELECT state FROM sessions WHERE id = $1")
            .bind(&id.0)
            .fetch_one(&pool)
            .await
            .expect("the finished row");
        assert!(state.is_empty(), "{} kept its flow state", id.0);
        assert_eq!(repo.pending(&id).await.map(drop), Err(Error::NotFound));
    }

    // A pending session keeps its state.
    repo.create(session("sess_clear_pending", b"still-pending"))
        .await
        .expect("create");
    let pending = repo
        .pending(&SessionId("sess_clear_pending".into()))
        .await
        .expect("pending");
    assert_eq!(pending.state.0, b"still-pending");
}

#[sqlx::test(migrator = "super::MIGRATOR")]
async fn dcr_client_secrets_are_sealed_and_bound_to_their_client(pool: PgPool) {
    let registry = PgClientRegistry::new(pool.clone(), sealer());
    let issuer = Url::parse("https://auth.example.com/tenant").expect("a URL");
    let first = OAuthClient {
        id: ClientId("dcr-1".into()),
        secret: Some(Secret("dcr-secret-0a7f3c-plaintext".into())),
        auth: ClientAuth::Basic,
    };
    let second = OAuthClient {
        id: ClientId("dcr-2".into()),
        secret: Some(Secret("dcr-secret-b81d22-plaintext".into())),
        auth: ClientAuth::Post,
    };
    registry
        .put_if_absent(&issuer, first.clone())
        .await
        .expect("put");
    registry
        .replace(&issuer, second.clone())
        .await
        .expect("replace");

    let rows = table_text(&pool, "oauth_clients").await;
    assert_absent(&rows, b"dcr-secret-0a7f3c-plaintext", "a DCR client secret");
    assert_absent(&rows, b"dcr-secret-b81d22-plaintext", "a DCR client secret");

    // One client's sealed secret copied onto another doesn't open.
    sqlx::query(
        "UPDATE oauth_clients SET secret = \
           (SELECT secret FROM oauth_clients WHERE client_id = 'dcr-1') \
         WHERE client_id = 'dcr-2'",
    )
    .execute(&pool)
    .await
    .expect("copy the sealed secret");
    let copied = registry.current(&issuer).await;
    assert!(
        matches!(copied, Err(Error::Unavailable)),
        "a secret sealed for another client must not open, got {copied:?}"
    );
    let first_back = registry
        .get(&issuer, &first.id)
        .await
        .expect("get")
        .expect("the first client");
    assert_eq!(first_back.secret, first.secret);
}

#[sqlx::test(migrator = "super::MIGRATOR")]
async fn add_replaced_never_changes_the_current_client(pool: PgPool) {
    let registry = PgClientRegistry::new(pool, sealer());
    let issuer = Url::parse("https://auth.example.com").expect("a URL");
    let client = |id: &str, secret: Option<&str>, auth| OAuthClient {
        id: ClientId(id.into()),
        secret: secret.map(|s| Secret(s.into())),
        auth,
    };

    // At an issuer with no client, it stays without a current one.
    let old = client("old-1", Some("old-secret-1"), ClientAuth::Post);
    registry
        .add_replaced(&issuer, old.clone())
        .await
        .expect("add");
    assert!(registry.current(&issuer).await.expect("current").is_none());
    let back = registry
        .get(&issuer, &old.id)
        .await
        .expect("get")
        .expect("stored");
    assert_eq!(
        (back.secret, back.auth),
        (old.secret.clone(), ClientAuth::Post)
    );

    // A first client still wins `put_if_absent`, and later adds leave it current.
    let current = client("current", Some("current-secret"), ClientAuth::Basic);
    let won = registry
        .put_if_absent(&issuer, current.clone())
        .await
        .expect("put");
    assert_eq!(won.id, current.id);
    let public = client("old-2", None, ClientAuth::None);
    registry
        .add_replaced(&issuer, public.clone())
        .await
        .expect("add");
    let now = registry
        .current(&issuer)
        .await
        .expect("current")
        .expect("one");
    assert_eq!(now.id, current.id);
    let back = registry
        .get(&issuer, &public.id)
        .await
        .expect("get")
        .expect("stored");
    assert_eq!((back.secret, back.auth), (None, ClientAuth::None));

    // Adding the current client's ID again changes nothing about it.
    registry
        .add_replaced(&issuer, client("current", Some("other"), ClientAuth::Post))
        .await
        .expect("add");
    let now = registry
        .current(&issuer)
        .await
        .expect("current")
        .expect("one");
    assert_eq!(
        (now.id, now.secret, now.auth),
        (current.id, current.secret, ClientAuth::Basic)
    );
}

// ---------- The lock across connections ----------

/// Two pools stand in for two instances of the service.
async fn two_instances(
    pool_opts: PgPoolOptions,
    opts: &PgConnectOptions,
) -> (PgRefreshLock, PgRefreshLock, PgPool) {
    let a = pool_opts
        .clone()
        .connect_with(opts.clone())
        .await
        .expect("pool a");
    let b = pool_opts
        .clone()
        .connect_with(opts.clone())
        .await
        .expect("pool b");
    let watcher = pool_opts.connect_with(opts.clone()).await.expect("watcher");
    (PgRefreshLock::new(a), PgRefreshLock::new(b), watcher)
}

async fn advisory_locks_held(pool: &PgPool) -> i64 {
    // pg_locks is server-wide, and other tests run in parallel.
    sqlx::query_scalar(
        "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND granted \
         AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
    )
    .fetch_one(pool)
    .await
    .expect("read pg_locks")
}

#[sqlx::test(migrator = "super::MIGRATOR")]
async fn advisory_lock_serialises_two_pools(pool_opts: PgPoolOptions, opts: PgConnectOptions) {
    let (a, b, watcher) = two_instances(pool_opts, &opts).await;
    let b = b.with_wait(Duration::from_millis(300));
    let id = connector_core::model::ConnectionId("conn_two_pools".into());
    let other = connector_core::model::ConnectionId("conn_two_pools_other".into());

    let held = a.acquire(&id).await.expect("a acquires");
    assert_eq!(advisory_locks_held(&watcher).await, 1);
    let refused = b.acquire(&id).await.map(drop);
    assert_eq!(
        refused,
        Err(Error::Unavailable),
        "b must wait for a's lock and give up after its wait"
    );
    let unrelated = b.acquire(&other).await.expect("another connection's lock");
    drop(unrelated);

    drop(held);
    let b_patient = b.with_wait(Duration::from_secs(10));
    let got = b_patient
        .acquire(&id)
        .await
        .expect("b acquires once a's guard dropped");
    drop(got);
}

/// A waiter that gives up must not end up holding the lock once Postgres
/// grants its abandoned request.
#[sqlx::test(migrator = "super::MIGRATOR")]
async fn an_abandoned_wait_leaves_no_lock_behind(pool_opts: PgPoolOptions, opts: PgConnectOptions) {
    let (a, b, watcher) = two_instances(pool_opts, &opts).await;
    let id = connector_core::model::ConnectionId("conn_abandoned".into());
    let held = a.acquire(&id).await.expect("a acquires");
    let gave_up = b
        .clone()
        .with_wait(Duration::from_millis(200))
        .acquire(&id)
        .await
        .map(drop);
    assert_eq!(gave_up, Err(Error::Unavailable));
    // Cancelled outright, mid-wait, too.
    let cancelled = tokio::time::timeout(Duration::from_millis(200), b.acquire(&id)).await;
    assert!(cancelled.is_err(), "b must still be waiting");

    drop(held);
    let again = a
        .with_wait(Duration::from_secs(10))
        .acquire(&id)
        .await
        .expect("the lock is free once a dropped it, despite b's abandoned waits");
    // Only a's new hold is granted: the abandoned waiters hold nothing.
    assert_eq!(advisory_locks_held(&watcher).await, 1);
    drop(again);
}

/// Waiters for one connection wait in this process, not on the pool: with a
/// pool of two, six acquires on one connection leave room for another
/// connection's refresh.
#[sqlx::test(migrator = "super::MIGRATOR")]
async fn waiters_on_one_connection_hold_one_pool_connection(
    pool_opts: PgPoolOptions,
    opts: PgConnectOptions,
) {
    let pool = pool_opts
        .max_connections(2)
        .acquire_timeout(Duration::from_secs(30))
        .connect_with(opts)
        .await
        .expect("a pool");
    let lock = PgRefreshLock::new(pool).with_wait(Duration::from_secs(30));
    let x = connector_core::model::ConnectionId("conn_busy".into());
    let y = connector_core::model::ConnectionId("conn_quiet".into());

    let held = lock.acquire(&x).await.expect("the first acquires x");
    let holder = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        drop(held);
    });
    let waiters: Vec<_> = (0..5)
        .map(|_| {
            let (lock, x) = (lock.clone(), x.clone());
            tokio::spawn(async move { lock.acquire(&x).await.map(drop) })
        })
        .collect();
    // Let every waiter reach its wait.
    tokio::time::sleep(Duration::from_millis(200)).await;

    let started = std::time::Instant::now();
    let other = tokio::time::timeout(Duration::from_secs(1), lock.acquire(&y))
        .await
        .expect("y must not wait behind x's waiters")
        .expect("y acquires");
    assert!(started.elapsed() < Duration::from_secs(1));
    drop(other);

    holder.await.expect("the holder");
    for waiter in waiters {
        assert_eq!(
            waiter.await.expect("a waiter"),
            Ok(()),
            "each waiter gets x in turn"
        );
    }
    // Releases finish on spawned tasks; the last share removes its entry.
    let empty = || {
        lock.local
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_empty()
    };
    for _ in 0..50 {
        if empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(empty(), "the last share removes its entry");
}
