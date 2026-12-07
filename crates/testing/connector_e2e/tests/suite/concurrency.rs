//! Many proxied calls race over HTTP on one connection whose rotating token
//! is about to expire: exactly one refresh reaches the vendor (the Postgres
//! advisory lock, then the row's version swap), none is refused, every call
//! succeeds. The same with the housekeeping sweep in the race.
//!
//! `#[sqlx::test]` runs on a current-thread runtime, so the calls interleave
//! at every await: the vendor yields around each token request, and a call
//! waiting for the lock waits on Postgres, holding its own connection.

use std::sync::Arc;

use connector_core::model::{ConnectionId, MacroUserId};
use connector_core::ports::inbound::Housekeeping;
use connector_e2e::api::ApiError;
use connector_e2e::{Reply, Stack, rows};
use connector_testkit::modes::{self, Mode};
use connector_testkit::world::PROD_ORIGIN;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::sync::Barrier;
use tokio::task::JoinHandle;

use super::ada;

/// Seeds each test sweeps, one stack each, on one database.
const SEEDS: u64 = 12;
/// Calls racing on one connection.
const CALLS: usize = 16;

/// A stack with the rotating-refresh mode and one connection whose token
/// expires within the service's refresh-early window.
async fn expiring(
    pool_opts: &PgPoolOptions,
    connect: &PgConnectOptions,
    seed: u64,
) -> (Arc<Stack>, Mode, ConnectionId, i64) {
    let stack = Stack::new(
        pool_opts.clone(),
        connect.clone(),
        seed,
        PROD_ORIGIN,
        vec![modes::oauth_pkce_rotating()],
    )
    .await;
    rows::truncate(&stack.pool).await;
    let mode = stack.mode("oauth_pkce_rotating").clone();
    let conn = stack.connect_ok(&ada(), &mode, "alice").await;
    let row = rows::connection(&stack.pool, &conn.id).await.expect("row");
    let expires_at = u64::try_from(row.expires_at.expect("the token expires")).expect("u64");
    stack
        .clock
        .set(expires_at - stack.config.refresh_early_secs / 2);
    (Arc::new(stack), mode, conn.id, row.version)
}

fn spawn_calls(
    stack: &Arc<Stack>,
    mode: &Mode,
    user: &MacroUserId,
    id: &ConnectionId,
    barrier: &Arc<Barrier>,
) -> Vec<JoinHandle<Result<Reply, ApiError>>> {
    (0..CALLS)
        .map(|_| {
            let (stack, mode, user, id, barrier) = (
                stack.clone(),
                mode.clone(),
                user.clone(),
                id.clone(),
                barrier.clone(),
            );
            tokio::spawn(async move {
                barrier.wait().await;
                stack.call_api(&user, &id, &mode).await
            })
        })
        .collect()
}

async fn assert_refreshed_once(
    seed: u64,
    stack: Arc<Stack>,
    mode: &Mode,
    id: &ConnectionId,
    version: i64,
    calls: Vec<JoinHandle<Result<Reply, ApiError>>>,
) {
    for call in calls {
        match call.await.expect("a call task") {
            Ok(reply) => assert_eq!(reply.status, 200, "seed {seed}: {}", reply.text()),
            Err(e) => panic!("seed {seed}: a racing call failed: {e:?}"),
        }
    }
    let stats = stack.vendor.stats(&mode.profile.name);
    assert_eq!(
        (stats.refreshes, stats.refused_refreshes),
        (1, 0),
        "seed {seed}: exactly one refresh, none refused"
    );
    let row = rows::connection(&stack.pool, id).await.expect("row");
    assert_eq!(row.status, "active", "seed {seed}");
    assert_eq!(row.version, version + 1, "seed {seed}: one credential swap");
    let stack =
        Arc::try_unwrap(stack).unwrap_or_else(|_| panic!("seed {seed}: a task kept the stack"));
    stack.finish().await;
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn racing_calls_on_an_expiring_rotating_grant_refresh_exactly_once(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    for seed in 0..SEEDS {
        let (stack, mode, id, version) = expiring(&pool_opts, &connect, seed).await;
        let barrier = Arc::new(Barrier::new(CALLS));
        let calls = spawn_calls(&stack, &mode, &ada(), &id, &barrier);
        assert_refreshed_once(seed, stack, &mode, &id, version, calls).await;
    }
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn refresh_due_racing_calls_refreshes_exactly_once(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    for seed in 0..SEEDS {
        let (stack, mode, id, version) = expiring(&pool_opts, &connect, seed).await;
        let barrier = Arc::new(Barrier::new(CALLS + 1));
        let calls = spawn_calls(&stack, &mode, &ada(), &id, &barrier);
        let sweep = {
            let (stack, barrier) = (stack.clone(), barrier.clone());
            tokio::spawn(async move {
                barrier.wait().await;
                stack.service.refresh_due(3600, 10).await
            })
        };
        let swept = sweep.await.expect("the sweep task");
        assert!(
            matches!(swept, Ok(0 | 1)),
            "seed {seed}: the sweep refreshed {swept:?}"
        );
        assert_refreshed_once(seed, stack, &mode, &id, version, calls).await;
    }
}
