//! Concurrency: two calls never burn a rotating refresh token, and two first
//! connects to an MCP server agree on one client.
//!
//! Many calls race on one connection whose token is about to expire, against
//! a vendor whose refresh tokens work once: exactly one refresh reaches the
//! vendor, none is refused, and every call succeeds. The same holds with the
//! housekeeping sweep in the race. Calls run on a multi-threaded runtime,
//! released together by a barrier, over many seeds.

use crate::world::Implementation;
use std::sync::Arc;

use crate::World;
use crate::modes::{self, Mode};
use crate::vendor::Consent;
use crate::world::PROD_ORIGIN;
use crate::world::call::Reply;
use crate::world::flow::{AtVendor, query};
use connector_core::model::{ConnectionId, MacroUserId, Screen, SessionOutcome, Status, Step};
use connector_core::ports::inbound::Housekeeping;
use tokio::sync::Barrier;
use tokio::task::JoinHandle;

/// Seeds the default run covers.
const SEEDS: u64 = 100;
/// Seeds the slow run covers.
const SLOW_SEEDS: u64 = 1000;
/// Calls racing on one connection.
const CALLS: usize = 16;

/// Awaits a task, re-raising its panic as is (so an unimplemented pipeline
/// fails the test with its own message).
async fn join<T>(task: JoinHandle<T>) -> T {
    match task.await {
        Ok(v) => v,
        Err(e) if e.is_panic() => std::panic::resume_unwind(e.into_panic()),
        Err(e) => panic!("task cancelled: {e}"),
    }
}

/// A world with the rotating-refresh mode and one connection whose token
/// expires within the service's refresh-early window.
async fn expiring(
    imp: &dyn Implementation,
    seed: u64,
) -> (Arc<World>, Mode, MacroUserId, ConnectionId) {
    let world =
        Arc::new(World::new(imp, seed, PROD_ORIGIN, vec![modes::oauth_pkce_rotating()]).await);
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let expires_at = world
        .stored(&conn.id)
        .expires_at
        .expect("the token expires");
    world
        .clock
        .set(expires_at - world.config.refresh_early_secs / 2);
    (world, mode, ada, conn.id)
}

fn spawn_calls(
    world: &Arc<World>,
    mode: &Mode,
    user: &MacroUserId,
    id: &ConnectionId,
    barrier: &Arc<Barrier>,
) -> Vec<JoinHandle<connector_core::model::Result<Reply>>> {
    (0..CALLS)
        .map(|_| {
            let (world, mode, user, id, barrier) = (
                world.clone(),
                mode.clone(),
                user.clone(),
                id.clone(),
                barrier.clone(),
            );
            tokio::spawn(async move {
                barrier.wait().await;
                world.call_api(&user, &id, &mode).await
            })
        })
        .collect()
}

async fn assert_all_succeeded(
    seed: u64,
    world: &World,
    vendor: &str,
    calls: Vec<JoinHandle<connector_core::model::Result<Reply>>>,
) {
    for call in calls {
        match join(call).await {
            Ok(reply) => assert_eq!(reply.status, 200, "seed {seed}"),
            Err(e) => panic!("seed {seed}: a racing call failed: {e:?}"),
        }
    }
    let stats = world.vendor.stats(vendor);
    assert_eq!(
        (stats.refreshes, stats.refused_refreshes),
        (1, 0),
        "seed {seed}: exactly one refresh, none refused"
    );
    assert!(
        world
            .connections
            .rows()
            .iter()
            .all(|r| r.connection.status == Status::Active),
        "seed {seed}: the connection stays active"
    );
}

async fn calls_refresh_once(imp: &dyn Implementation, seed: u64) {
    let (world, mode, ada, id) = expiring(imp, seed).await;
    let barrier = Arc::new(Barrier::new(CALLS));
    let calls = spawn_calls(&world, &mode, &ada, &id, &barrier);
    assert_all_succeeded(seed, &world, &mode.profile.name, calls).await;
    world.assert_no_canary_leaked();
}

/// Concurrent calls on an expiring rotating grant refresh exactly once.
pub async fn concurrent_calls_on_an_expiring_rotating_grant_refresh_exactly_once(
    imp: &dyn Implementation,
) {
    for seed in 0..SEEDS {
        calls_refresh_once(imp, seed).await;
    }
}

/// Concurrent calls refresh exactly once over a thousand seeds.
pub async fn concurrent_calls_refresh_exactly_once_over_a_thousand_seeds(imp: &dyn Implementation) {
    for seed in 0..SLOW_SEEDS {
        calls_refresh_once(imp, seed).await;
    }
}

/// Refresh due racing calls refreshes exactly once.
pub async fn refresh_due_racing_calls_refreshes_exactly_once(imp: &dyn Implementation) {
    for seed in 0..SEEDS {
        let (world, mode, ada, id) = expiring(imp, seed).await;
        let barrier = Arc::new(Barrier::new(CALLS + 1));
        let calls = spawn_calls(&world, &mode, &ada, &id, &barrier);
        let sweep = {
            let (world, barrier) = (world.clone(), barrier.clone());
            tokio::spawn(async move {
                barrier.wait().await;
                world
                    .service
                    .refresh_due(world.config.refresh_early_secs * 2, 10)
                    .await
            })
        };
        let swept = join(sweep).await;
        assert!(
            matches!(swept, Ok(0 | 1)),
            "seed {seed}: the sweep refreshed at most the one connection: {swept:?}"
        );
        assert_all_succeeded(seed, &world, &mode.profile.name, calls).await;
    }
}

/// Two first mcp connects at once agree on one client.
pub async fn two_first_mcp_connects_at_once_agree_on_one_client(imp: &dyn Implementation) {
    for seed in 0..SEEDS / 2 {
        let world = Arc::new(World::new(imp, seed, PROD_ORIGIN, vec![modes::mcp_dcr()]).await);
        let mode = world.mode("mcp_dcr").clone();
        let users = [World::user("ada"), World::user("ben")];
        let mut sessions = Vec::new();
        for user in &users {
            sessions.push(world.begin(user, &mode).await.expect("begin"));
        }

        // Both open the hosted page at once: both discover, maybe both register.
        let barrier = Arc::new(Barrier::new(2));
        let opened: Vec<JoinHandle<_>> = sessions
            .iter()
            .map(|s| {
                let (world, barrier, id) = (world.clone(), barrier.clone(), s.id.clone());
                tokio::spawn(async move {
                    barrier.wait().await;
                    world.open(&id).await
                })
            })
            .collect();
        let mut at = Vec::new();
        for (session, task) in sessions.iter().zip(opened) {
            match join(task).await {
                Ok(Screen::Step(Step::Redirect(url))) => at.push(AtVendor {
                    session: session.clone(),
                    url,
                }),
                other => panic!("seed {seed}: expected a redirect, got {other:?}"),
            }
        }
        let ids: Vec<Option<String>> = at
            .iter()
            .map(|a| query(&a.url).get("client_id").cloned())
            .collect();
        assert!(ids[0].is_some(), "seed {seed}");
        assert_eq!(
            ids[0], ids[1],
            "seed {seed}: both flows use the winning client"
        );
        let registrations = world.vendor.stats(&mode.profile.name).registrations;
        assert!(
            (1..=2).contains(&registrations),
            "seed {seed}: {registrations} registrations"
        );

        // Both finish, and both grants refresh with the one client.
        let mut conns = Vec::new();
        for (user, (a, account)) in users.iter().zip(at.iter().zip(["alice", "bob"])) {
            let back = world
                .consent_at_vendor(
                    a,
                    &Consent::Approve {
                        account: account.into(),
                    },
                )
                .unwrap_or_else(|r| panic!("seed {seed}: the vendor refused: {r:?}"));
            let screen = world.arrive(back).await;
            assert!(
                matches!(screen, Ok(Screen::Done { .. })),
                "seed {seed}: {screen:?}"
            );
            match world.outcome(user, &a.session.id).await {
                Ok(SessionOutcome::Connected(c)) => conns.push(c),
                other => panic!("seed {seed}: expected Connected, got {other:?}"),
            }
        }
        let latest = conns
            .iter()
            .filter_map(|c| world.stored(&c.id).expires_at)
            .max()
            .expect("MCP tokens expire");
        world.clock.set(latest + 1);
        for (user, conn) in users.iter().zip(&conns) {
            let reply = world.call_api(user, &conn.id, &mode).await;
            assert!(
                matches!(&reply, Ok(r) if r.status == 200),
                "seed {seed}: {reply:?}"
            );
        }
        let stats = world.vendor.stats(&mode.profile.name);
        assert_eq!(
            (stats.refreshes, stats.refused_refreshes),
            (2, 0),
            "seed {seed}"
        );
        world.assert_no_canary_leaked();
    }
}
