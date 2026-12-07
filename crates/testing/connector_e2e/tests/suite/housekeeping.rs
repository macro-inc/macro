//! The scheduler's two jobs on real rows. Housekeeping has no route (the
//! binary's scheduler calls the port), so the suite calls `Housekeeping` on
//! the stack's service and checks the rows and the API afterwards.

use connector_core::model::{Event, SessionOutcome, Status};
use connector_core::ports::inbound::Housekeeping;
use connector_e2e::{Stack, browser, rows};
use connector_testkit::T0;
use connector_testkit::modes;
use connector_testkit::vendor::Consent;
use connector_testkit::world::PROD_ORIGIN;
use http::StatusCode;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

use super::{SEED, ada, eve};

fn secs(v: Option<i64>) -> u64 {
    u64::try_from(v.expect("the token expires")).expect("u64")
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn refresh_due_refreshes_exactly_the_due_rows_oldest_first_up_to_limit(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = Stack::new(
        pool_opts,
        connect,
        SEED,
        PROD_ORIGIN,
        vec![modes::oauth_pkce_rotating(), modes::oauth_code()],
    )
    .await;
    let mode = stack.mode("oauth_pkce_rotating").clone();
    let forever = stack.mode("oauth_code").clone();

    let first = stack.connect_ok(&ada(), &mode, "alice").await;
    stack.clock.advance(60);
    let second = stack.connect_ok(&eve(), &mode, "alice").await;
    stack.clock.advance(60);
    let third = stack.connect_ok(&ada(), &mode, "bob").await;
    stack.clock.advance(600);
    let late = stack.connect_ok(&eve(), &mode, "bob").await;
    let never = stack.connect_ok(&ada(), &forever, "alice").await;
    assert_eq!(
        rows::connection(&stack.pool, &never.id)
            .await
            .expect("row")
            .expires_at,
        None
    );
    let row = |id| {
        let pool = stack.pool.clone();
        async move { rows::connection(&pool, &id).await.expect("row") }
    };
    let ttl = secs(row(late.id.clone()).await.expires_at) - stack.now();
    let before: Vec<_> =
        futures::future::join_all([&first, &second, &third, &late].map(|c| row(c.id.clone())))
            .await;

    // Past half their lifetime, three rows are due under a horizon of half
    // the lifetime (`late`, 1210 s old, isn't); at most two are taken,
    // oldest first.
    stack.clock.advance(ttl / 2 - 590);
    let vendor_before = stack.vendor.stats(&mode.profile.name);
    assert_eq!(stack.service.refresh_due(ttl / 2, 2).await, Ok(2));
    let after: Vec<_> =
        futures::future::join_all([&first, &second, &third, &late].map(|c| row(c.id.clone())))
            .await;
    let bumped: Vec<bool> = before
        .iter()
        .zip(&after)
        .map(|(b, a)| a.version == b.version + 1)
        .collect();
    assert_eq!(
        bumped,
        [true, true, false, false],
        "the two oldest due rows"
    );
    assert_eq!(secs(after[0].expires_at), stack.now() + ttl);
    let vendor_after = stack.vendor.stats(&mode.profile.name);
    assert_eq!(vendor_after.refreshes - vendor_before.refreshes, 2);
    assert_eq!(
        vendor_after.api_calls, vendor_before.api_calls,
        "a sweep calls no API"
    );

    // The next round takes the third; then nothing is due.
    assert_eq!(stack.service.refresh_due(ttl / 2, 2).await, Ok(1));
    assert_eq!(row(third.id.clone()).await.version, before[2].version + 1);
    assert_eq!(stack.service.refresh_due(ttl / 2, 2).await, Ok(0));
    assert_eq!(row(late.id.clone()).await.version, before[3].version);
    assert_eq!(row(never.id.clone()).await.expires_at, None);
    stack.finish().await;
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn refresh_due_turns_a_revoked_grant_into_needs_reauth_in_the_row_and_the_outbox(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = Stack::new(
        pool_opts,
        connect,
        SEED,
        PROD_ORIGIN,
        vec![modes::oauth_pkce_rotating()],
    )
    .await;
    let mode = stack.mode("oauth_pkce_rotating").clone();
    let conn = stack.connect_ok(&ada(), &mode, "alice").await;
    let row = rows::connection(&stack.pool, &conn.id).await.expect("row");
    stack.vendor.controls(&mode.profile.name).revoke("alice");
    stack.clock.set(secs(row.expires_at) - 10);

    assert_eq!(stack.service.refresh_due(3600, 10).await, Ok(0));
    let row = rows::connection(&stack.pool, &conn.id).await.expect("row");
    assert_eq!(row.status, "needs_reauth");
    assert_eq!(
        stack.get(&ada(), &conn.id).await.map(|c| c.status),
        Ok(Status::NeedsReauth)
    );
    let changed = Event::StatusChanged {
        user: ada(),
        connection: conn.id.clone(),
        status: Status::NeedsReauth,
    };
    assert!(rows::events(&stack.pool).await.contains(&changed));
    // A row needing reauth isn't swept again.
    let refreshes = stack.vendor.stats(&mode.profile.name).refused_refreshes;
    assert_eq!(stack.service.refresh_due(3600, 10).await, Ok(0));
    assert_eq!(
        stack.vendor.stats(&mode.profile.name).refused_refreshes,
        refreshes
    );
    stack.finish().await;
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn expire_sessions_marks_only_overdue_pending_rows_and_their_pages_are_refused(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = Stack::new(
        pool_opts,
        connect,
        SEED,
        PROD_ORIGIN,
        vec![modes::oauth_code()],
    )
    .await;
    let mode = stack.mode("oauth_code").clone();
    let ttl = stack.config.session_ttl_secs;
    let mut early = Vec::new();
    for _ in 0..3 {
        early.push(stack.begin(&ada(), &mode).await.expect("begin"));
    }
    stack
        .run_session(&ada(), &mode, &early[2], &Consent::approve("alice"))
        .await
        .connected();
    stack.clock.advance(300);
    let late = stack.begin(&ada(), &mode).await.expect("begin");
    assert_eq!(rows::session_count(&stack.pool).await, 4);

    stack.clock.set(T0 + ttl + 1);
    assert_eq!(stack.service.expire_sessions().await, Ok(2));
    for s in &early[..2] {
        assert!(matches!(
            stack.outcome(&ada(), &s.id).await,
            Ok(SessionOutcome::Expired)
        ));
        let stored = rows::session_outcome(&stack.pool, &s.id).await;
        assert!(stored.is_some_and(|o| o.contains("Expired")), "row outcome");
        let page = stack.public(browser::get(&s.url)).await;
        assert!(
            page.error()
                .is_some_and(|e| matches!(e.status.as_u16(), 400 | 404)),
            "an expired session's page: {} {}",
            page.status,
            page.text()
        );
        assert_ne!(page.status, StatusCode::SEE_OTHER);
    }
    assert!(matches!(
        stack.outcome(&ada(), &early[2].id).await,
        Ok(SessionOutcome::Connected(_))
    ));
    assert!(matches!(
        stack.outcome(&ada(), &late.id).await,
        Ok(SessionOutcome::Pending)
    ));
    assert_eq!(rows::session_outcome(&stack.pool, &late.id).await, None);
    assert_eq!(
        stack.service.expire_sessions().await,
        Ok(0),
        "nothing new is overdue"
    );

    stack.clock.set(T0 + 300 + ttl + 1);
    assert_eq!(stack.service.expire_sessions().await, Ok(1));
    assert!(matches!(
        stack.outcome(&ada(), &late.id).await,
        Ok(SessionOutcome::Expired)
    ));
    stack.finish().await;
}
