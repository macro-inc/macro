//! Every auth mode, end to end over HTTP and Postgres: begin over the
//! private API → hosted page → vendor consent → callback → `Connected` →
//! proxied call → token expires → one refresh → grant revoked → 409
//! `needs_reauth` → reconnect keeps the `ConnectionId` → a second account →
//! disconnect revokes upstream and the row is gone. Steps a mode can't do
//! (`connector_testkit::world::caps`) are skipped by name.

use connector_core::model::{Connection, Error, Event, MacroUserId, SessionOutcome, Status};
use connector_e2e::Stack;
use connector_e2e::api::ApiError;
use connector_e2e::rows;
use connector_testkit::modes::{self, Mode};
use connector_testkit::vendor::{Consent, StreamMode};
use connector_testkit::world::PROD_ORIGIN;
use connector_testkit::world::call::{api_request, fixed_api_host, mcp_endpoint_path};
use connector_testkit::world::caps::{Caps, caps};
use connector_testkit::world::flow::assert_lands_with_only_the_session;
use connector_testkit::world::journey::needed_config;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

use super::{SEED, ada};

/// Fails the journey with a message naming the step.
macro_rules! check {
    ($cond:expr, $($fmt:tt)+) => {
        if !$cond {
            return Err(format!($($fmt)+));
        }
    };
}

/// The vendor account connected first.
const FIRST: &str = "alice";
/// The vendor account connected second.
const SECOND: &str = "bob";

async fn run(pool_opts: PgPoolOptions, connect: PgConnectOptions, name: &str) {
    let stack = Stack::new(pool_opts, connect, SEED, PROD_ORIGIN, modes::all()).await;
    let mode = stack.mode(name).clone();
    if let Err(e) = journey(&stack, &ada(), &mode, caps(name)).await {
        panic!("mode {name}: {e}");
    }
    stack.finish().await;
}

macro_rules! journeys {
    ($($mode:ident),* $(,)?) => {
        /// One test per auth mode, each on a stack with every mode installed.
        mod journey_for {
            use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
            $(
                #[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
                async fn $mode(pool_opts: PgPoolOptions, connect: PgConnectOptions) {
                    super::run(pool_opts, connect, stringify!($mode)).await;
                }
            )*
        }
        const JOURNEY_MODES: &[&str] = &[$(stringify!($mode)),*];
    };
}

journeys!(
    oauth_code,
    oauth_pkce_rotating,
    shop_scoped,
    nested_token,
    app_install,
    api_key,
    basic,
    client_credentials,
    mcp_cimd,
    mcp_dcr,
    mcp_catalog,
    oauth_alias,
);

#[test]
fn every_testkit_mode_has_a_journey() {
    let names: Vec<&str> = modes::all().iter().map(|m| m.name).collect();
    assert_eq!(names, JOURNEY_MODES, "add the new mode to journeys!(...)");
}

async fn journey(stack: &Stack, user: &MacroUserId, mode: &Mode, caps: Caps) -> Result<(), String> {
    let name = &mode.profile.name;
    let controls = stack.vendor.controls(name);

    // Connect.
    let conn = connect(stack, user, mode, FIRST).await?;
    check_connected(stack, user, mode, &conn).await?;
    let connected = count(
        stack,
        |e| matches!(e, Event::Connected(c) if c.id == conn.id),
    )
    .await;
    check!(
        connected == 1,
        "connect: {connected} Connected events in the outbox"
    );
    let listed = stack.list(user).await;
    check!(
        listed == Ok(vec![conn.clone()]),
        "connect: GET /connections shows {listed:?}"
    );
    let row = stored(stack, &conn).await?;
    check!(
        row.expires_at.is_some() == caps.expires,
        "connect: stored expires_at is {:?}, but the mode {} expire",
        row.expires_at,
        if caps.expires { "does" } else { "doesn't" }
    );

    // Call: the vendor answers; the audit log says who called what.
    let before = stack.vendor.stats(name);
    let whole = stack
        .call_api(user, &conn.id, mode)
        .await
        .map_err(|e| format!("call: {e:?}"))?;
    check!(
        whole.status == 200,
        "call: status {}: {}",
        whole.status,
        whole.text()
    );
    check!(!whole.body.is_empty(), "call: empty body");
    let after = stack.vendor.stats(name);
    check!(
        after.api_calls == before.api_calls + 1,
        "call: the vendor answered {} calls, expected one",
        after.api_calls - before.api_calls
    );
    check_audit(stack, user, mode, &conn).await?;

    // The body streams through the edge as the vendor sends it.
    controls.stream(StreamMode::Chunks(4));
    let chunked = stack
        .call_api(user, &conn.id, mode)
        .await
        .map_err(|e| format!("streamed call: {e:?}"))?;
    controls.stream(StreamMode::Whole);
    check!(chunked.body == whole.body, "streamed call: body differs");
    let peeks = mode
        .resolved
        .as_ref()
        .is_some_and(|d| d.hooks.contains_key("classify"));
    check!(
        peeks || chunked.body.len() <= 4 || chunked.frames > 1,
        "streamed call: a {}-byte body sent in 4-byte chunks arrived in {} frame(s)",
        chunked.body.len(),
        chunked.frames
    );

    // The token expires: the next call refreshes first, once.
    if caps.expires {
        let row = stored(stack, &conn).await?;
        let expires_at = row.expires_at.ok_or("expiry: no expires_at")?;
        stack
            .clock
            .set(u64::try_from(expires_at).map_err(|e| e.to_string())? + 1);
        let before = stack.vendor.stats(name);
        let reply = stack
            .call_api(user, &conn.id, mode)
            .await
            .map_err(|e| format!("call after expiry: {e:?}"))?;
        check!(
            reply.status == 200,
            "call after expiry: status {}",
            reply.status
        );
        let after = stack.vendor.stats(name);
        if caps.refreshes {
            check!(
                after.refreshes == before.refreshes + 1,
                "call after expiry: {} refreshes, expected one",
                after.refreshes - before.refreshes
            );
            check!(
                after.refused_calls == before.refused_calls,
                "call after expiry: the vendor refused a call; refresh before calling"
            );
            let new = stored(stack, &conn).await?;
            check!(
                new.version == row.version + 1,
                "refresh: version went from {} to {}",
                row.version,
                new.version
            );
            check!(
                new.sealed != row.sealed,
                "refresh: the sealed credential didn't change"
            );
            let now = i64::try_from(stack.now()).map_err(|e| e.to_string())?;
            check!(
                new.expires_at.is_some_and(|t| t > now),
                "refresh: new expires_at {:?} isn't after now ({now})",
                new.expires_at
            );
        }
    }

    // The grant is revoked at the vendor: 409 needs_reauth, and Macro is told.
    controls.revoke(FIRST);
    let res = stack.call_api(user, &conn.id, mode).await;
    check!(
        is_needs_reauth(&res, &conn),
        "call after revoke: expected 409 needs_reauth, got {res:?}"
    );
    let got = stack.get(user, &conn.id).await;
    check!(
        got.as_ref().is_ok_and(|c| c.status == Status::NeedsReauth),
        "after revoke: GET shows {got:?}"
    );
    let row = stored(stack, &conn).await?;
    check!(
        row.status == "needs_reauth",
        "after revoke: row status {}",
        row.status
    );
    let changed = Event::StatusChanged {
        user: user.clone(),
        connection: conn.id.clone(),
        status: Status::NeedsReauth,
    };
    check!(
        rows::events(&stack.pool).await.contains(&changed),
        "after revoke: no {changed:?} in the outbox"
    );
    let sent = stack.vendor.requests().len();
    let res = stack.call_api(user, &conn.id, mode).await;
    check!(
        is_needs_reauth(&res, &conn),
        "second call after revoke: expected 409 needs_reauth, got {res:?}"
    );
    check!(
        stack.vendor.requests().len() == sent,
        "second call after revoke: a connection needing reauth reached the vendor"
    );

    // Reconnecting the same account keeps the connection and revives it.
    let again = connect(stack, user, mode, FIRST).await?;
    check!(
        again.id == conn.id,
        "reconnect: new ConnectionId {:?}",
        again.id
    );
    check!(
        again.status == Status::Active,
        "reconnect: status {:?}",
        again.status
    );
    check_connected(stack, user, mode, &again).await?;
    let reply = stack
        .call_api(user, &conn.id, mode)
        .await
        .map_err(|e| format!("call after reconnect: {e:?}"))?;
    check!(
        reply.status == 200,
        "call after reconnect: status {}",
        reply.status
    );

    // A second vendor account is a second connection.
    if caps.separate_accounts {
        let other = connect(stack, user, mode, SECOND).await?;
        check!(other.id != conn.id, "second account: reused {:?}", conn.id);
        check!(
            other.account.id != conn.account.id,
            "second account: same account ID"
        );
        check_connected(stack, user, mode, &other).await?;
        let mut listed: Vec<_> = stack
            .list(user)
            .await
            .map_err(|e| format!("second account: list: {e:?}"))?
            .into_iter()
            .map(|c| c.id)
            .collect();
        listed.sort();
        let mut expected = vec![conn.id.clone(), other.id.clone()];
        expected.sort();
        check!(listed == expected, "second account: list shows {listed:?}");
    }

    // Disconnect: revoked upstream where the mode can, the row deleted, Macro told.
    let before = stack.vendor.stats(name);
    let res = stack.disconnect(user, &conn.id).await;
    let revoke = if caps.revokes_upstream {
        connector_core::model::RevokeOutcome::Revoked
    } else {
        connector_core::model::RevokeOutcome::NotRevocable
    };
    check!(
        res == Ok(revoke),
        "disconnect: {res:?}, expected {revoke:?}"
    );
    let after = stack.vendor.stats(name);
    if caps.revokes_upstream {
        check!(
            after.revocations == before.revocations + 1,
            "disconnect: {} revocations at the vendor, expected one",
            after.revocations - before.revocations
        );
        check!(
            after.live_grants + 1 == before.live_grants,
            "disconnect: live grants went from {} to {}",
            before.live_grants,
            after.live_grants
        );
    } else {
        check!(
            after.revocations == before.revocations,
            "disconnect: the mode can't revoke, yet the vendor saw a revocation"
        );
    }
    let got = stack.get(user, &conn.id).await;
    check!(
        got.as_ref().is_err_and(|e| e.is(404, "not_found")),
        "after disconnect: GET shows {got:?}"
    );
    check!(
        rows::connection(&stack.pool, &conn.id).await.is_none(),
        "after disconnect: the row is still stored"
    );
    let res = stack.call_api(user, &conn.id, mode).await;
    check!(
        res.as_ref().is_err_and(|e| e.is(404, "not_found")),
        "call after disconnect: {res:?}"
    );
    let res = stack.disconnect(user, &conn.id).await;
    check!(
        res.as_ref().is_err_and(|e| e.is(404, "not_found")),
        "second disconnect: {res:?}"
    );
    let gone = Event::Disconnected {
        user: user.clone(),
        connection: conn.id.clone(),
        revoke: Some(revoke),
    };
    let n = count(stack, |e| *e == gone).await;
    check!(n == 1, "disconnect: {n} Disconnected events in the outbox");
    Ok(())
}

/// Connects `account` in a fresh browser, approving everything; the flow
/// must end on Macro's callback carrying only the session ID.
async fn connect(
    stack: &Stack,
    user: &MacroUserId,
    mode: &Mode,
    account: &str,
) -> Result<Connection, String> {
    let session = stack
        .begin(user, mode)
        .await
        .map_err(|e| format!("connect {account}: begin: {e:?}"))?;
    let run = stack
        .run_session(user, mode, &session, &Consent::approve(account))
        .await;
    match (&run.outcome, &run.landing) {
        (Ok(SessionOutcome::Connected(c)), Ok(landing)) => {
            assert_lands_with_only_the_session(landing, &stack.web_callback(), &session.id);
            Ok(c.clone())
        }
        (outcome, landing) => Err(format!(
            "connect {account}: outcome {outcome:?}, landing {landing:?}, transcript {:#?}",
            run.transcript
        )),
    }
}

/// A fresh connection is the user's, active, of the right provider, what
/// GET returns, announced in the outbox, and stores the config its
/// definition needs after connecting.
async fn check_connected(
    stack: &Stack,
    user: &MacroUserId,
    mode: &Mode,
    conn: &Connection,
) -> Result<(), String> {
    check!(conn.user == *user, "connect: belongs to {:?}", conn.user);
    check!(
        conn.status == Status::Active,
        "connect: status {:?}",
        conn.status
    );
    if let Some(def) = &mode.def {
        check!(
            conn.provider == def.id,
            "connect: provider {:?}",
            conn.provider
        );
    }
    let got = stack.get(user, &conn.id).await;
    check!(
        got.as_ref() == Ok(conn),
        "connect: GET shows {got:?}, the flow said {conn:?}"
    );
    check!(
        rows::events(&stack.pool)
            .await
            .contains(&Event::Connected(conn.clone())),
        "connect: no Event::Connected({conn:?}) in the outbox"
    );
    let row = stored(stack, conn).await?;
    check!(
        row.user_id == conn.user.to_string() && row.provider == conn.provider.0,
        "connect: the row is {}'s {}",
        row.user_id,
        row.provider
    );
    if let Some(def) = &mode.resolved {
        let config: serde_json::Value =
            serde_json::from_str(&row.config).map_err(|e| e.to_string())?;
        for key in needed_config(def) {
            check!(
                config.get(&key).is_some(),
                "connect: the stored config {config} has no `{key}`"
            );
        }
    }
    Ok(())
}

/// The last audit row is the call just made: who, what, the status, no query.
async fn check_audit(
    stack: &Stack,
    user: &MacroUserId,
    mode: &Mode,
    conn: &Connection,
) -> Result<(), String> {
    let req = api_request(mode);
    let entries = rows::audit(&stack.pool).await;
    let entry = entries.last().ok_or("call: nothing in the audit log")?;
    check!(entry.user == *user, "audit: user {:?}", entry.user);
    check!(
        entry.connection == conn.id,
        "audit: connection {:?}",
        entry.connection
    );
    check!(
        entry.provider == conn.provider,
        "audit: provider {:?}",
        entry.provider
    );
    check!(
        entry.method == req.method().as_str(),
        "audit: method {}",
        entry.method
    );
    check!(entry.status == 200, "audit: status {}", entry.status);
    check!(entry.at == stack.now(), "audit: at {}", entry.at);
    if let Some(host) = fixed_api_host(mode) {
        check!(
            entry.host == host,
            "audit: host {}, expected {host}",
            entry.host
        );
    }
    if let Some(endpoint) = mcp_endpoint_path(mode) {
        check!(
            entry.path == endpoint,
            "audit: path {} isn't {endpoint}",
            entry.path
        );
    } else {
        check!(
            entry.path.ends_with(req.uri().path()),
            "audit: path {} isn't the call's {}",
            entry.path,
            req.uri().path()
        );
    }
    check!(
        !entry.path.contains('?'),
        "audit: path {} keeps the query",
        entry.path
    );
    Ok(())
}

async fn stored(stack: &Stack, conn: &Connection) -> Result<rows::ConnectionRow, String> {
    rows::connection(&stack.pool, &conn.id)
        .await
        .ok_or_else(|| format!("no row for {:?}", conn.id))
}

async fn count(stack: &Stack, pred: impl Fn(&Event) -> bool) -> usize {
    rows::events(&stack.pool)
        .await
        .iter()
        .filter(|e| pred(e))
        .count()
}

fn is_needs_reauth<T>(res: &Result<T, ApiError>, conn: &Connection) -> bool {
    matches!(res, Err(e) if e.is(409, "needs_reauth")
        && e.error == Some(Error::NeedsReauth(conn.id.clone())))
}
