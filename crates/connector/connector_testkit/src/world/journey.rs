//! The journey every auth mode runs end to end: connect → call → token
//! expires → refresh → grant revoked → `NeedsReauth` → reconnect keeps the
//! connection → a second account gets its own → disconnect revokes and
//! deletes. Steps a mode can't do (see [`Caps`]) are skipped by name.

use std::collections::BTreeSet;

use connector_core::model::{
    AuditEntry, Connection, Error, Event, MacroUserId, SessionOutcome, Status, StoredConnection,
};
use connector_core::ports::inbound::Connections;
use connector_core::provider_def::{ConnectDef, FormCredential, ProviderDef};

use super::World;
use super::call::{api_request, fixed_api_host, mcp_endpoint_path, placeholders};
use super::caps::{self, Caps};
use crate::modes::Mode;
use crate::vendor::{Consent, StreamMode};

/// Fails the journey with a message naming the step.
macro_rules! check {
    ($cond:expr, $($fmt:tt)+) => {
        if !$cond {
            return Err(format!($($fmt)+));
        }
    };
}

/// The Macro user journeys act for.
pub const JOURNEY_USER: &str = "ada";
/// The vendor account a journey connects first.
pub const FIRST_ACCOUNT: &str = "alice";
/// The vendor account a journey connects second.
pub const SECOND_ACCOUNT: &str = "bob";

/// Runs the whole journey for `mode` in `world` as [`JOURNEY_USER`].
pub async fn full(world: &World, mode: &Mode, caps: Caps) -> Result<(), String> {
    full_as(world, &World::user(JOURNEY_USER), mode, caps).await
}

/// Runs the whole journey for `mode` in `world` as `user`, who must have no
/// connections yet, skipping what `caps` says the mode can't do. `Err` names
/// the first step that went wrong (a flow that doesn't connect included); a
/// panic inside the service (an unimplemented pipeline) propagates as is.
///
/// Besides each step's outcome it checks what a definition's mistakes
/// would break: every connection stores the config its definition needs
/// after connecting (see [`check_config`]), a revoked grant is read as
/// revoked by the classifier (`NeedsReauth`), and disconnect revokes at the
/// vendor exactly when `caps` says it can.
pub async fn full_as(
    world: &World,
    user: &MacroUserId,
    mode: &Mode,
    caps: Caps,
) -> Result<(), String> {
    let user = user.clone();
    let name = &mode.profile.name;
    let controls = world.vendor.controls(name);

    // Connect.
    let conn = connect(world, &user, mode, FIRST_ACCOUNT).await?;
    check_connected(world, &user, mode, &conn, FIRST_ACCOUNT).await?;
    check!(
        count_connected(world, &conn) == 1,
        "connect: expected one Event::Connected for {:?}, got {:?}",
        conn.id,
        world.events.events()
    );
    let listed = world.service.list(&user).await;
    check!(
        listed == Ok(vec![conn.clone()]),
        "connect: list shows {listed:?}, expected only {conn:?}"
    );
    let row = world.stored(&conn.id);
    check!(
        row.expires_at.is_some() == caps.expires,
        "connect: stored expires_at is {:?}, but the mode {} expire",
        row.expires_at,
        if caps.expires { "does" } else { "doesn't" }
    );

    // Call: the vendor answers, the audit says who called what.
    let before = world.vendor.stats(name);
    let whole = world
        .call_api(&user, &conn.id, mode)
        .await
        .map_err(|e| format!("call: {e:?}"))?;
    check!(whole.status == 200, "call: status {}", whole.status);
    check!(!whole.body.is_empty(), "call: empty body");
    let after = world.vendor.stats(name);
    check!(
        after.api_calls == before.api_calls + 1,
        "call: the vendor answered {} calls, expected one",
        after.api_calls - before.api_calls
    );
    check_audit(world, &user, mode, &conn)?;

    // The body streams through as the vendor sends it.
    controls.stream(StreamMode::Chunks(4));
    let chunked = world
        .call_api(&user, &conn.id, mode)
        .await
        .map_err(|e| format!("streamed call: {e:?}"))?;
    controls.stream(StreamMode::Whole);
    check!(
        chunked.body == whole.body,
        "streamed call: body differs from the whole one"
    );
    let peeks = mode
        .resolved
        .as_ref()
        .is_some_and(|d| d.hooks.contains_key("classify"));
    check!(
        peeks || chunked.body.len() <= 4 || chunked.frames > 1,
        "streamed call: a {}-byte body sent in 4-byte chunks arrived in {} frame(s): it was buffered",
        chunked.body.len(),
        chunked.frames
    );

    // The token expires: the next call refreshes first.
    if caps.expires {
        let row = world.stored(&conn.id);
        let expires_at = row.expires_at.ok_or("expiry: no expires_at")?;
        world.clock.set(expires_at + 1);
        let before = world.vendor.stats(name);
        let reply = world
            .call_api(&user, &conn.id, mode)
            .await
            .map_err(|e| format!("call after expiry: {e:?}"))?;
        check!(
            reply.status == 200,
            "call after expiry: status {}",
            reply.status
        );
        let after = world.vendor.stats(name);
        if caps.refreshes {
            check!(
                after.refreshes == before.refreshes + 1,
                "call after expiry: {} refreshes at the vendor, expected one",
                after.refreshes - before.refreshes
            );
            check!(
                after.refused_calls == before.refused_calls,
                "call after expiry: the vendor refused a call; the token must be refreshed before calling, not after a 401"
            );
            check_refreshed(world, &row)?;
        }
    }

    // The grant is revoked at the vendor: NeedsReauth, and Macro is told.
    controls.revoke(FIRST_ACCOUNT);
    let res = world.call_api(&user, &conn.id, mode).await;
    check!(
        matches!(&res, Err(Error::NeedsReauth(id)) if id == &conn.id),
        "call after revoke: expected NeedsReauth({:?}), got {res:?}",
        conn.id
    );
    let got = world.service.get(&user, &conn.id).await;
    check!(
        got.as_ref().is_ok_and(|c| c.status == Status::NeedsReauth),
        "after revoke: get shows {got:?}, expected NeedsReauth"
    );
    let changed = Event::StatusChanged {
        user: user.clone(),
        connection: conn.id.clone(),
        status: Status::NeedsReauth,
    };
    check!(
        world.events.events().contains(&changed),
        "after revoke: no {changed:?} in {:?}",
        world.events.events()
    );
    // A connection that needs reconnecting isn't called again.
    let sent = world.vendor.requests().len();
    let res = world.call_api(&user, &conn.id, mode).await;
    check!(
        matches!(&res, Err(Error::NeedsReauth(id)) if id == &conn.id),
        "second call after revoke: expected NeedsReauth, got {res:?}"
    );
    check!(
        world.vendor.requests().len() == sent,
        "second call after revoke: a connection needing reauth reached the vendor"
    );

    // Reconnecting the same account keeps the connection and revives it.
    let again = connect(world, &user, mode, FIRST_ACCOUNT).await?;
    check!(
        again.id == conn.id,
        "reconnect: new ConnectionId {:?}, expected {:?}",
        again.id,
        conn.id
    );
    check!(
        again.status == Status::Active,
        "reconnect: status {:?}",
        again.status
    );
    check_connected(world, &user, mode, &again, FIRST_ACCOUNT).await?;
    let reply = world
        .call_api(&user, &conn.id, mode)
        .await
        .map_err(|e| format!("call after reconnect: {e:?}"))?;
    check!(
        reply.status == 200,
        "call after reconnect: status {}",
        reply.status
    );

    // A second vendor account is a second connection.
    if caps.separate_accounts {
        let other = connect(world, &user, mode, SECOND_ACCOUNT).await?;
        check!(
            other.id != conn.id,
            "second account: reused ConnectionId {:?}",
            conn.id
        );
        check!(
            other.account.id != conn.account.id,
            "second account: same account ID {:?}",
            other.account.id
        );
        check_connected(world, &user, mode, &other, SECOND_ACCOUNT).await?;
        let mut listed: Vec<_> = world
            .service
            .list(&user)
            .await
            .map_err(|e| format!("second account: list: {e:?}"))?
            .into_iter()
            .map(|c| c.id)
            .collect();
        listed.sort();
        let mut expected = vec![conn.id.clone(), other.id.clone()];
        expected.sort();
        check!(
            listed == expected,
            "second account: list shows {listed:?}, expected {expected:?}"
        );
    }

    // Disconnect: revoked upstream where the mode can, deleted, Macro told.
    let before = world.vendor.stats(name);
    let res = world.service.disconnect(&user, &conn.id).await;
    world.note("disconnect", &res);
    let revoke = if caps.revokes_upstream {
        connector_core::model::RevokeOutcome::Revoked
    } else {
        connector_core::model::RevokeOutcome::NotRevocable
    };
    check!(
        res == Ok(revoke),
        "disconnect: {res:?}, expected {revoke:?}"
    );
    let after = world.vendor.stats(name);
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
    let got = world.service.get(&user, &conn.id).await;
    check!(
        got == Err(Error::NotFound),
        "after disconnect: get shows {got:?}"
    );
    check!(
        !world.is_stored(&conn.id),
        "after disconnect: the row is still stored"
    );
    let res = world.call_api(&user, &conn.id, mode).await;
    check!(
        matches!(res, Err(Error::NotFound)),
        "call after disconnect: {res:?}"
    );
    let res = world.service.disconnect(&user, &conn.id).await;
    check!(res == Err(Error::NotFound), "second disconnect: {res:?}");
    let gone = Event::Disconnected {
        user: user.clone(),
        connection: conn.id.clone(),
        revoke: Some(revoke),
    };
    check!(
        world.events.events().iter().filter(|e| **e == gone).count() == 1,
        "disconnect: expected one {gone:?} in {:?}",
        world.events.events()
    );
    Ok(())
}

/// The conformance journey for a definition: the whole journey ([`full_as`])
/// with the capabilities the definition implies ([`caps::for_def`]), as a
/// user of its own (`ada.<mode name>`), so every definition can run in one
/// world. `mode.profile` must be `Profile::from_def` of the definition,
/// untuned, as [`crate::modes::of_def`] builds it. Panics for a mode
/// without a definition.
pub async fn short(world: &World, mode: &Mode) -> Result<(), String> {
    let def = mode
        .resolved
        .as_ref()
        .unwrap_or_else(|| panic!("mode {} has no definition", mode.name));
    let user = World::user(&format!("{JOURNEY_USER}.{}", mode.name));
    full_as(world, &user, mode, caps::for_def(def)).await
}

/// Connects vendor account `account` of `mode` for `user` in a fresh
/// browser, approving everything; `Err` says how the flow went instead.
async fn connect(
    world: &World,
    user: &MacroUserId,
    mode: &Mode,
    account: &str,
) -> Result<Connection, String> {
    let session = world
        .begin(user, mode)
        .await
        .map_err(|e| format!("connect {account}: begin: {e:?}"))?;
    let run = world
        .run_session(user, mode, &session, &Consent::approve(account))
        .await;
    match &run.outcome {
        Ok(SessionOutcome::Connected(c)) => {
            world.note("connection", c);
            Ok(c.clone())
        }
        other => Err(format!(
            "connect {account}: outcome {other:?}, landing {:?}, transcript {:#?}",
            run.landing, run.transcript
        )),
    }
}

/// A fresh connection is the user's, active, of the right provider (the
/// definition's own ID, an alias's included), stored, and what `get` returns.
fn check_connected_sync(user: &MacroUserId, mode: &Mode, conn: &Connection) -> Result<(), String> {
    check!(
        conn.user == *user,
        "connect: connection belongs to {:?}",
        conn.user
    );
    check!(
        conn.status == Status::Active,
        "connect: status {:?}",
        conn.status
    );
    if let Some(def) = &mode.def {
        check!(
            conn.provider == def.id,
            "connect: provider {:?}, expected {:?}",
            conn.provider,
            def.id
        );
    }
    Ok(())
}

async fn check_connected(
    world: &World,
    user: &MacroUserId,
    mode: &Mode,
    conn: &Connection,
    account: &str,
) -> Result<(), String> {
    check_connected_sync(user, mode, conn)?;
    check_config(world, mode, conn, account)?;
    let got = world.service.get(user, &conn.id).await;
    world.note("get", &got);
    check!(
        got.as_ref() == Ok(conn),
        "connect: get shows {got:?}, the flow said {conn:?}"
    );
    check!(
        world
            .events
            .events()
            .contains(&Event::Connected(conn.clone())),
        "connect: no Event::Connected({conn:?}) in {:?}",
        world.events.events()
    );
    Ok(())
}

/// The stored config holds every key [`needed_config`] names for the
/// definition, and each config field (a shop asked first) exactly as vendor
/// account `account` typed it. Nothing to check for an MCP server named by
/// URL: its definition is the catalog's.
pub fn check_config(
    world: &World,
    mode: &Mode,
    conn: &Connection,
    account: &str,
) -> Result<(), String> {
    let Some(def) = &mode.resolved else {
        return Ok(());
    };
    let config = world.stored(&conn.id).config;
    for key in needed_config(def) {
        check!(
            config.0.contains_key(&key),
            "connect {account}: the stored config {config:?} has no `{key}`, which the definition needs after connecting"
        );
    }
    for field in config_fields(def) {
        let Some(typed) = world.vendor.typed(&mode.profile.name, account, &field) else {
            continue;
        };
        check!(
            config.0.get(&field) == Some(&typed),
            "connect {account}: config `{field}` is {:?}, but {account} typed {typed:?}",
            config.0.get(&field)
        );
    }
    Ok(())
}

/// The config keys a connection of the resolved definition `def` needs
/// after connecting: every `token_config` and `identify.config` key, every
/// field kept as config, every `{placeholder}` in the token and revoke URLs
/// (a refresh, a minted installation token and a revocation come after
/// connecting), and every one in the base URL and allowed hosts (every call).
pub fn needed_config(def: &ProviderDef) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = def
        .identify
        .iter()
        .flat_map(|i| i.config.keys().cloned())
        .collect();
    keys.extend(config_fields(def));
    let mut templates: Vec<&str> = Vec::new();
    if let Some(api) = &def.api {
        templates.push(&api.base_url);
        templates.extend(api.allowed_hosts.iter().map(String::as_str));
    }
    match &def.connect {
        Some(ConnectDef::Oauth2Code {
            token_url,
            revoke_url,
            token_config,
            ..
        }) => {
            keys.extend(token_config.keys().cloned());
            templates.push(token_url);
            templates.extend(revoke_url.as_deref());
        }
        Some(ConnectDef::AppInstall { token_url, .. }) => templates.push(token_url),
        Some(ConnectDef::Form {
            credential: FormCredential::ClientCredentials { token_url },
            ..
        }) => templates.push(token_url),
        Some(ConnectDef::Form { .. } | ConnectDef::McpOauth { .. }) | None => {}
    }
    for template in templates {
        keys.extend(placeholders(template));
    }
    keys
}

/// The names of `def`'s fields kept in config: a form's, or those asked first.
fn config_fields(def: &ProviderDef) -> Vec<String> {
    let fields = match &def.connect {
        Some(ConnectDef::Oauth2Code { ask_first, .. }) => ask_first.as_slice(),
        Some(ConnectDef::Form { fields, .. }) => fields.as_slice(),
        Some(ConnectDef::AppInstall { .. } | ConnectDef::McpOauth { .. }) | None => &[],
    };
    fields
        .iter()
        .filter(|f| f.config)
        .map(|f| f.name.clone())
        .collect()
}

fn count_connected(world: &World, conn: &Connection) -> usize {
    world
        .events
        .events()
        .iter()
        .filter(|e| matches!(e, Event::Connected(c) if c.id == conn.id))
        .count()
}

/// The last audit entry is the call just made, with no more than who, what
/// and the status.
fn check_audit(
    world: &World,
    user: &MacroUserId,
    mode: &Mode,
    conn: &Connection,
) -> Result<(), String> {
    let req = api_request(mode);
    let entries = world.audit.entries();
    let entry: &AuditEntry = entries.last().ok_or("call: nothing audited")?;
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
    check!(
        entry.at == connector_core::ports::outbound::Clock::now(world.clock.as_ref()),
        "audit: at {}",
        entry.at
    );
    if let Some(host) = fixed_api_host(mode) {
        check!(
            entry.host == host,
            "audit: host {}, expected {host}",
            entry.host
        );
    }
    if let Some(endpoint) = mcp_endpoint_path(mode) {
        // `/` is the MCP endpoint: the path sent is the endpoint's.
        check!(
            entry.path == endpoint,
            "audit: path {} isn't the MCP endpoint's {endpoint}",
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
        "audit: path {} keeps the query, which can hold secrets",
        entry.path
    );
    Ok(())
}

/// The row was refreshed: a new credential version that expires later.
fn check_refreshed(world: &World, old: &StoredConnection) -> Result<(), String> {
    let new = world.stored(&old.connection.id);
    check!(
        new.version > old.version,
        "refresh: version stayed {}",
        old.version
    );
    check!(
        new.sealed != old.sealed,
        "refresh: the sealed credential didn't change"
    );
    let now = connector_core::ports::outbound::Clock::now(world.clock.as_ref());
    check!(
        new.expires_at.is_some_and(|t| t > now),
        "refresh: new expires_at {:?} isn't after now ({now})",
        new.expires_at
    );
    Ok(())
}
