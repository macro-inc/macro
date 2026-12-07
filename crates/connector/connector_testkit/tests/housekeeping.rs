//! Housekeeping: the scheduler's two jobs.
//!
//! `refresh_due` refreshes exactly the active connections whose token
//! expires within the horizon, oldest first and at most `limit`, returns how
//! many it refreshed, skips connections that need reauth or never expire,
//! turns `invalid_grant` into `NeedsReauth` (and tells Macro), and keeps an
//! idle grant on rotating refresh tokens alive indefinitely.
//! `expire_sessions` marks only overdue pending sessions `Expired`, and an
//! expired session's page and callback are refused.

use connector_core::model::{
    Connection, ConnectionId, Error, Event, SessionOutcome, Status, StoredConnection,
};
use connector_core::ports::inbound::{Connections, Housekeeping};
use connector_core::ports::outbound::Clock;
use connector_testkit::World;
use connector_testkit::clock::T0;
use connector_testkit::modes::{self, Mode};
use connector_testkit::vendor::Consent;
use connector_testkit::world::PROD_ORIGIN;
use connector_testkit::world::flow::is_refused;

const SEED: u64 = 0x40c;

fn rotating() -> (World, Mode) {
    let world = World::new(
        SEED,
        PROD_ORIGIN,
        vec![modes::oauth_pkce_rotating(), modes::api_key()],
    );
    let mode = world.mode("oauth_pkce_rotating").clone();
    (world, mode)
}

/// How long the vendor's access tokens live, read off a fresh connection.
fn ttl(world: &World, conn: &Connection) -> u64 {
    world
        .stored(&conn.id)
        .expires_at
        .expect("the token expires")
        - world.clock.now()
}

fn row(world: &World, id: &ConnectionId) -> StoredConnection {
    world.stored(id)
}

#[tokio::test]
async fn refresh_due_refreshes_only_connections_expiring_within_the_horizon() {
    let (world, mode) = rotating();
    let ada = World::user("ada");
    let early = world.connect_ok(&ada, &mode, "alice").await;
    let ttl = ttl(&world, &early);
    world.clock.advance(600);
    let late = world.connect_ok(&ada, &mode, "bob").await;
    let (early_row, late_row) = (row(&world, &early.id), row(&world, &late.id));

    let before = world.vendor.stats(&mode.profile.name);
    // `early` expires in ttl - 600, `late` in ttl: only `early` is due.
    let refreshed = world.service.refresh_due(ttl - 300, 10).await;
    assert_eq!(refreshed, Ok(1));
    let after = world.vendor.stats(&mode.profile.name);
    assert_eq!(after.refreshes - before.refreshes, 1);
    assert_eq!(after.api_calls, before.api_calls, "a sweep calls no API");

    let now = world.clock.now();
    let early_new = row(&world, &early.id);
    assert!(early_new.version > early_row.version);
    assert_eq!(early_new.expires_at, Some(now + ttl));
    let late_new = row(&world, &late.id);
    assert_eq!(late_new.version, late_row.version, "not due, not touched");
    assert_eq!(late_new.expires_at, late_row.expires_at);
    world.assert_no_canary_leaked();
}

#[tokio::test]
async fn refresh_due_takes_at_most_limit_oldest_first_and_counts_them() {
    let (world, mode) = rotating();
    let (ada, ben) = (World::user("ada"), World::user("ben"));
    let mut conns = Vec::new();
    for (user, account) in [(&ada, "alice"), (&ada, "bob"), (&ben, "alice")] {
        conns.push(world.connect_ok(user, &mode, account).await);
        world.clock.advance(10);
    }
    let ttl = row(&world, &conns[2].id).expires_at.expect("expires") - (T0 + 20);
    // All three expire within the next 60 s, still live.
    world.clock.set(T0 + 20 + ttl - 60);
    let versions: Vec<u64> = conns.iter().map(|c| row(&world, &c.id).version).collect();

    assert_eq!(world.service.refresh_due(600, 2).await, Ok(2));
    let bumped: Vec<bool> = conns
        .iter()
        .zip(&versions)
        .map(|(c, v)| row(&world, &c.id).version > *v)
        .collect();
    assert_eq!(bumped, [true, true, false], "the two that expire first");

    assert_eq!(
        world.service.refresh_due(600, 2).await,
        Ok(1),
        "the one left"
    );
    assert!(row(&world, &conns[2].id).version > versions[2]);
    assert_eq!(
        world.service.refresh_due(600, 2).await,
        Ok(0),
        "nothing left"
    );
    assert_eq!(world.vendor.stats(&mode.profile.name).refreshes, 3);
}

#[tokio::test]
async fn refresh_due_skips_connections_needing_reauth_and_ones_that_never_expire() {
    let (world, mode) = rotating();
    let key_mode = world.mode("api_key").clone();
    let ada = World::user("ada");
    let revoked = world.connect_ok(&ada, &mode, "alice").await;
    let live = world.connect_ok(&ada, &mode, "bob").await;
    let key = world.connect_ok(&ada, &key_mode, "alice").await;
    assert_eq!(row(&world, &key.id).expires_at, None);

    world.vendor.controls(&mode.profile.name).revoke("alice");
    let res = world.call_api(&ada, &revoked.id, &mode).await;
    assert!(matches!(res, Err(Error::NeedsReauth(_))), "{res:?}");

    let before = world.vendor.stats(&mode.profile.name);
    let key_before = world.vendor.stats(&key_mode.profile.name);
    let key_row = row(&world, &key.id);
    world.clock.advance(ttl(&world, &live));
    assert_eq!(world.service.refresh_due(u64::MAX / 4, 100).await, Ok(1));
    let after = world.vendor.stats(&mode.profile.name);
    assert_eq!(after.refreshes - before.refreshes, 1, "only the live one");
    assert_eq!(
        after.refused_refreshes, before.refused_refreshes,
        "a connection needing reauth isn't tried"
    );
    assert_eq!(world.vendor.stats(&key_mode.profile.name), key_before);
    assert_eq!(row(&world, &key.id).version, key_row.version);
    assert_eq!(
        world.service.get(&ada, &revoked.id).await.map(|c| c.status),
        Ok(Status::NeedsReauth)
    );
}

#[tokio::test]
async fn refresh_due_turns_invalid_grant_into_needs_reauth_and_tells_macro() {
    let (world, mode) = rotating();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    world.vendor.controls(&mode.profile.name).revoke("alice");
    world.clock.advance(ttl(&world, &conn) - 60);

    assert_eq!(
        world.service.refresh_due(600, 10).await,
        Ok(0),
        "a refused refresh isn't counted as refreshed"
    );
    assert_eq!(world.vendor.stats(&mode.profile.name).refused_refreshes, 1);
    assert_eq!(
        world.service.get(&ada, &conn.id).await.map(|c| c.status),
        Ok(Status::NeedsReauth)
    );
    assert!(world.events.events().contains(&Event::StatusChanged {
        user: ada.clone(),
        connection: conn.id.clone(),
        status: Status::NeedsReauth,
    }));
    assert_eq!(
        world.service.refresh_due(600, 10).await,
        Ok(0),
        "and isn't tried again"
    );
    assert_eq!(world.vendor.stats(&mode.profile.name).refused_refreshes, 1);
    world.assert_no_canary_leaked();
}

#[tokio::test]
async fn refresh_due_keeps_an_idle_rotating_grant_alive_across_many_horizons() {
    let (world, mode) = rotating();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let ttl = ttl(&world, &conn);
    let (horizon, step) = (ttl / 4, ttl - ttl / 8);
    const ROUNDS: usize = 48;
    for round in 0..ROUNDS {
        world.clock.advance(step);
        assert_eq!(
            world.service.refresh_due(horizon, 10).await,
            Ok(1),
            "round {round}"
        );
    }
    let stats = world.vendor.stats(&mode.profile.name);
    assert_eq!((stats.refreshes, stats.refused_refreshes), (ROUNDS, 0));
    let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
    assert_eq!(
        reply.status, 200,
        "the grant is alive after {ROUNDS} idle rounds"
    );
    assert_eq!(world.vendor.stats(&mode.profile.name).refreshes, ROUNDS);
    world.assert_no_canary_leaked();
}

#[tokio::test]
async fn expire_sessions_marks_only_overdue_pending_sessions() {
    let world = World::new(SEED, PROD_ORIGIN, vec![modes::oauth_code()]);
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let ttl = world.config.session_ttl_secs;
    let mut early = Vec::new();
    for _ in 0..3 {
        early.push(world.begin(&ada, &mode).await.expect("begin"));
    }
    world
        .run_session(
            &ada,
            &mode,
            &early[2],
            &Consent::Approve {
                account: "alice".into(),
            },
        )
        .await
        .connected();
    world.clock.advance(300);
    let late = world.begin(&ada, &mode).await.expect("begin");

    world.clock.set(T0 + ttl + 1);
    assert_eq!(world.service.expire_sessions().await, Ok(2));
    for s in &early[..2] {
        assert!(matches!(
            world.outcome(&ada, &s.id).await,
            Ok(SessionOutcome::Expired)
        ));
    }
    assert!(matches!(
        world.outcome(&ada, &early[2].id).await,
        Ok(SessionOutcome::Connected(_))
    ));
    assert!(matches!(
        world.outcome(&ada, &late.id).await,
        Ok(SessionOutcome::Pending)
    ));
    assert_eq!(
        world.service.expire_sessions().await,
        Ok(0),
        "nothing new is overdue"
    );

    world.clock.set(T0 + 300 + ttl + 1);
    assert_eq!(world.service.expire_sessions().await, Ok(1));
    assert!(matches!(
        world.outcome(&ada, &late.id).await,
        Ok(SessionOutcome::Expired)
    ));
}

#[tokio::test]
async fn an_expired_sessions_page_and_callback_are_refused() {
    let world = World::new(SEED, PROD_ORIGIN, vec![modes::oauth_code()]);
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let at = world.to_vendor(&ada, &mode, "alice").await;
    let back = world
        .consent_at_vendor(
            &at,
            &Consent::Approve {
                account: "alice".into(),
            },
        )
        .expect("consent");

    world.clock.advance(world.config.session_ttl_secs + 1);
    let res = world.arrive(back.clone()).await;
    assert!(is_refused(&res), "callback before the sweep: {res:?}");
    // Refusing the callback may already have marked the session expired;
    // either way the sweep finds nothing else.
    let swept = world.service.expire_sessions().await;
    assert!(matches!(swept, Ok(0 | 1)), "the sweep: {swept:?}");
    let res = world.arrive(back).await;
    assert!(is_refused(&res), "callback after the sweep: {res:?}");
    let res = world.open(&at.session.id).await;
    assert!(is_refused(&res), "page after the sweep: {res:?}");

    assert_eq!(
        world.vendor.stats(&mode.profile.name).code_exchanges,
        0,
        "an expired session's code is never exchanged"
    );
    assert!(matches!(
        world.outcome(&ada, &at.session.id).await,
        Ok(SessionOutcome::Expired)
    ));
    assert!(world.connections.rows().is_empty());
    assert_eq!(world.service.list(&ada).await, Ok(vec![]));
}
