//! Housekeeping: the scheduler's two jobs.
//!
//! `refresh_due` refreshes exactly the active connections whose token
//! expires within the horizon (or is past half its lifetime, when that is
//! sooner: a short-lived token isn't refreshed every round), oldest first
//! and at most `limit`, returns how
//! many it refreshed, skips connections that need reauth or never expire,
//! turns `invalid_grant` into `NeedsReauth` (and tells Macro), and keeps an
//! idle grant on rotating refresh tokens alive indefinitely.
//! `expire_sessions` marks only overdue pending sessions `Expired`, and an
//! expired session's page and callback are refused.

use crate::World;
use crate::clock::T0;
use crate::modes::{self, Mode};
use crate::vendor::Consent;
use crate::world::Implementation;
use crate::world::PROD_ORIGIN;
use crate::world::flow::is_refused;
use connector_core::model::{
    Connection, ConnectionId, Error, Event, SessionOutcome, Status, StoredConnection,
};
use connector_core::ports::inbound::{Connections, Housekeeping};
use connector_core::ports::outbound::Clock;

const SEED: u64 = 0x40c;

async fn rotating(imp: &dyn Implementation) -> (World, Mode) {
    let world = World::new(
        imp,
        SEED,
        PROD_ORIGIN,
        vec![modes::oauth_pkce_rotating(), modes::api_key()],
    )
    .await;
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

/// Refresh due refreshes only connections expiring within the horizon.
pub async fn refresh_due_refreshes_only_connections_expiring_within_the_horizon(
    imp: &dyn Implementation,
) {
    let (world, mode) = rotating(imp).await;
    let ada = World::user("ada");
    let early = world.connect_ok(&ada, &mode, "alice").await;
    let ttl = ttl(&world, &early);
    world.clock.advance(ttl / 2 + 200);
    let late = world.connect_ok(&ada, &mode, "bob").await;
    let (early_row, late_row) = (row(&world, &early.id), row(&world, &late.id));

    let before = world.vendor.stats(&mode.profile.name);
    // `early` expires in ttl/2 - 200, `late` in ttl: with a horizon of half
    // their lifetime, only `early` is due.
    let refreshed = world.service.refresh_due(ttl / 2, 10).await;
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

/// A token shorter-lived than the horizon (six minutes against fifteen, as
/// Coda's) is refreshed at about half its life, not on every round: a sweep
/// every minute for eight minutes refreshes it twice, and it never expires
/// on the way.
pub async fn refresh_due_refreshes_a_short_lived_token_at_half_its_life(imp: &dyn Implementation) {
    const LIFETIME: u64 = 360;
    const HORIZON: u64 = 900;
    const ROUND: u64 = 60;
    let mut mode = modes::oauth_pkce_rotating();
    mode.profile = mode.profile.token_ttl(Some(LIFETIME));
    let world = World::new(imp, SEED, PROD_ORIGIN, vec![mode.clone()]).await;
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    assert_eq!(ttl(&world, &conn), LIFETIME);

    let before = world.vendor.stats(&mode.profile.name);
    let mut swept = 0;
    for _ in 0..8 {
        world.clock.advance(ROUND);
        swept += world.service.refresh_due(HORIZON, 10).await.expect("round");
        let expires_at = row(&world, &conn.id).expires_at.expect("expires");
        assert!(expires_at > world.clock.now(), "the token never lapses");
    }
    let refreshes = world.vendor.stats(&mode.profile.name).refreshes - before.refreshes;
    assert_eq!((swept, refreshes), (2, 2), "about once per half lifetime");
    assert_eq!(row(&world, &conn.id).connection.status, Status::Active);
    world.assert_no_canary_leaked();
}

/// Refresh due takes at most limit oldest first and counts them.
pub async fn refresh_due_takes_at_most_limit_oldest_first_and_counts_them(
    imp: &dyn Implementation,
) {
    let (world, mode) = rotating(imp).await;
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

/// Refresh due skips connections needing reauth and ones that never expire.
pub async fn refresh_due_skips_connections_needing_reauth_and_ones_that_never_expire(
    imp: &dyn Implementation,
) {
    let (world, mode) = rotating(imp).await;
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

/// Refresh due turns invalid grant into needs reauth and tells macro.
pub async fn refresh_due_turns_invalid_grant_into_needs_reauth_and_tells_macro(
    imp: &dyn Implementation,
) {
    let (world, mode) = rotating(imp).await;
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

/// Refresh due keeps an idle rotating grant alive across many horizons.
pub async fn refresh_due_keeps_an_idle_rotating_grant_alive_across_many_horizons(
    imp: &dyn Implementation,
) {
    let (world, mode) = rotating(imp).await;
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

/// Expire sessions marks only overdue pending sessions.
pub async fn expire_sessions_marks_only_overdue_pending_sessions(imp: &dyn Implementation) {
    let world = World::new(imp, SEED, PROD_ORIGIN, vec![modes::oauth_code()]).await;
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

/// An expired sessions page and callback are refused.
pub async fn an_expired_sessions_page_and_callback_are_refused(imp: &dyn Implementation) {
    let world = World::new(imp, SEED, PROD_ORIGIN, vec![modes::oauth_code()]).await;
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
