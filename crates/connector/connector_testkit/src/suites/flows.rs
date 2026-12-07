//! Full flows: every user journey works end to end through the inbound
//! ports, against a strict simulated vendor and a simulated browser.
//!
//! Every auth mode runs the same journey (connect → call → token expires →
//! refresh first → grant revoked → `NeedsReauth` + event → reconnect keeps the
//! `ConnectionId` → a second account gets a new one → disconnect revokes and
//! deletes), skipping by name only the steps the mode can't do. Then each way
//! a flow or a call can go wrong: declined, expired and reused sessions,
//! another user, bad input, every vendor failure the classifiers know (and
//! a refresh refused for Macro's own client, which is not the user's
//! revocation), the client rules (retired clients, CIMD, DCR), and scopes:
//! the caller's reach the vendor exactly, a scope with a space is refused,
//! and what the user granted is what is stored.
//!
//! Providers as Nango models them: an alias shares its parent's OAuth app
//! (client, redirect URI, secrets) yet is its own provider under its own
//! base URL, and an MCP provider is listed with kind `Mcp` and serves its
//! MCP endpoint at path `/`.

use crate::world::Implementation;
use std::collections::BTreeMap;

use crate::World;
use crate::browser::BrowserError;
use crate::clock::T0;
use crate::modes::{self, Mode};
use crate::vendor::{Consent, Down, Misbehave, Seen, StreamMode};
use crate::world::call::{MCP_TOOLS_LIST, api_def, api_request, is_mcp};
use crate::world::caps::caps;
use crate::world::flow::{
    AtVendor, CONFIRM_PARAM, assert_lands_with_only_the_session, is_refused, query,
};
use crate::world::{PROD_ORIGIN, WEB_CALLBACK, journey, parse};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use connector_core::model::{
    ClientId, ConnectOptions, ConnectTarget, Error, Event, ProviderId, ProviderKind, Scope, Screen,
    SessionOutcome, Status, Step,
};
use connector_core::ports::inbound::{Connect, Connections, Housekeeping};
use connector_core::provider_def::{ConnectDef, ProviderDef};

const SEED: u64 = 0xf10;

fn approve(account: &str) -> Consent {
    Consent::Approve {
        account: account.to_owned(),
    }
}

async fn world(imp: &dyn Implementation, modes: Vec<Mode>) -> World {
    World::new(imp, SEED, PROD_ORIGIN, modes).await
}

/// `mode`'s definition, resolved (an alias's inherited sections filled in).
fn def(mode: &Mode) -> &ProviderDef {
    mode.resolved
        .as_ref()
        .unwrap_or_else(|| panic!("mode {} has no definition", mode.name))
}

fn connect_def(mode: &Mode) -> &ConnectDef {
    def(mode)
        .connect
        .as_ref()
        .unwrap_or_else(|| panic!("mode {} has no connect", mode.name))
}

fn connected_events(world: &World) -> usize {
    world
        .events
        .events()
        .iter()
        .filter(|e| matches!(e, Event::Connected(_)))
        .count()
}

async fn run_journey(imp: &dyn Implementation, name: &str) {
    let world = world(imp, modes::all()).await;
    let mode = world.mode(name).clone();
    journey::full(&world, &mode, caps(name))
        .await
        .unwrap_or_else(|e| panic!("mode {name}: {e}"));
    world.assert_no_canary_leaked();
}

/// The modes with a journey case, in `modes::all()` order; the in-process
/// binary checks the two lists agree.
pub const JOURNEY_MODES: &[&str] = &[
    "oauth_code",
    "oauth_pkce_rotating",
    "shop_scoped",
    "nested_token",
    "app_install",
    "api_key",
    "basic",
    "client_credentials",
    "mcp_cimd",
    "mcp_dcr",
    "mcp_catalog",
    "oauth_alias",
];

/// The whole journey of mode `oauth_code`, in a world with every mode installed.
pub async fn journey_for_oauth_code(imp: &dyn Implementation) {
    run_journey(imp, "oauth_code").await;
}

/// The whole journey of mode `oauth_pkce_rotating`, in a world with every mode installed.
pub async fn journey_for_oauth_pkce_rotating(imp: &dyn Implementation) {
    run_journey(imp, "oauth_pkce_rotating").await;
}

/// The whole journey of mode `shop_scoped`, in a world with every mode installed.
pub async fn journey_for_shop_scoped(imp: &dyn Implementation) {
    run_journey(imp, "shop_scoped").await;
}

/// The whole journey of mode `nested_token`, in a world with every mode installed.
pub async fn journey_for_nested_token(imp: &dyn Implementation) {
    run_journey(imp, "nested_token").await;
}

/// The whole journey of mode `app_install`, in a world with every mode installed.
pub async fn journey_for_app_install(imp: &dyn Implementation) {
    run_journey(imp, "app_install").await;
}

/// The whole journey of mode `api_key`, in a world with every mode installed.
pub async fn journey_for_api_key(imp: &dyn Implementation) {
    run_journey(imp, "api_key").await;
}

/// The whole journey of mode `basic`, in a world with every mode installed.
pub async fn journey_for_basic(imp: &dyn Implementation) {
    run_journey(imp, "basic").await;
}

/// The whole journey of mode `client_credentials`, in a world with every mode installed.
pub async fn journey_for_client_credentials(imp: &dyn Implementation) {
    run_journey(imp, "client_credentials").await;
}

/// The whole journey of mode `mcp_cimd`, in a world with every mode installed.
pub async fn journey_for_mcp_cimd(imp: &dyn Implementation) {
    run_journey(imp, "mcp_cimd").await;
}

/// The whole journey of mode `mcp_dcr`, in a world with every mode installed.
pub async fn journey_for_mcp_dcr(imp: &dyn Implementation) {
    run_journey(imp, "mcp_dcr").await;
}

/// The whole journey of mode `mcp_catalog`, in a world with every mode installed.
pub async fn journey_for_mcp_catalog(imp: &dyn Implementation) {
    run_journey(imp, "mcp_catalog").await;
}

/// The whole journey of mode `oauth_alias`, in a world with every mode installed.
pub async fn journey_for_oauth_alias(imp: &dyn Implementation) {
    run_journey(imp, "oauth_alias").await;
}

/// Connect publishes connected once with what the session reports.
pub async fn connect_publishes_connected_once_with_what_the_session_reports(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let run = world.connect(&ada, &mode, &approve("alice")).await;
    let conn = run.connected();
    assert_eq!(world.events.events(), vec![Event::Connected(conn.clone())]);
    assert_eq!(world.service.get(&ada, &conn.id).await, Ok(conn.clone()));
    assert_lands_with_only_the_session(
        run.landing
            .as_ref()
            .expect("the flow ends on Macro's callback"),
        &parse(WEB_CALLBACK),
        &run.session.id,
    );
    world.assert_no_canary_leaked();
}

/// Providers lists every installed catalog app and nothing else.
pub async fn providers_lists_every_installed_catalog_app_and_nothing_else(
    imp: &dyn Implementation,
) {
    let world = world(imp, modes::all()).await;
    let providers = world.service.providers().await.expect("providers");
    world.note("providers", &providers);
    let mut listed: Vec<(ProviderId, String, ProviderKind)> = providers
        .iter()
        .map(|p| (p.id.clone(), p.name.clone(), p.kind))
        .collect();
    listed.sort_by(|a, b| a.0.cmp(&b.0));
    // REST APIs are `Api`; a provider with an MCP endpoint is `Mcp`.
    let mut expected: Vec<(ProviderId, String, ProviderKind)> = world
        .modes
        .iter()
        .filter(|m| m.def.is_some())
        .map(|m| {
            let d = def(m);
            let kind = if is_mcp(m) {
                ProviderKind::Mcp
            } else {
                ProviderKind::Api
            };
            (d.id.clone(), d.name.clone(), kind)
        })
        .collect();
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        listed, expected,
        "MCP servers named by URL aren't in the catalog"
    );
    world.assert_no_canary_leaked();
}

/// Providers reports a catalog mcp server with kind mcp.
pub async fn providers_reports_a_catalog_mcp_server_with_kind_mcp(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code(), modes::mcp_catalog()]).await;
    let providers = world.service.providers().await.expect("providers");
    world.note("providers", &providers);
    let kind_of = |id: &str| {
        providers
            .iter()
            .find(|p| p.id.0 == id)
            .map(|p| p.kind)
            .unwrap_or_else(|| panic!("{id} isn't listed: {providers:?}"))
    };
    assert_eq!(kind_of("mcp_catalog"), ProviderKind::Mcp);
    assert_eq!(kind_of("oauth_code"), ProviderKind::Api);
    world.assert_no_canary_leaked();
}

/// An mcp providers root path is its mcp endpoint.
pub async fn an_mcp_providers_root_path_is_its_mcp_endpoint(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::mcp_catalog()]).await;
    let mode = world.mode("mcp_catalog").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let api = api_def(&mode);
    let endpoint = format!(
        "{}{}",
        api.base_url.trim_end_matches('/'),
        api.mcp_endpoint.as_deref().expect("an MCP endpoint")
    );
    let req = api_request(&mode);
    assert_eq!(req.uri(), "/", "the caller names the endpoint as /");
    let sent = world.vendor.requests().len();
    let reply = world.call(&ada, &conn.id, req).await.expect("call");
    assert_eq!(reply.status, 200);
    let seen = &world.vendor.requests()[sent..];
    assert_eq!(seen.len(), 1, "one request: {seen:?}");
    assert_eq!(
        seen[0].url.as_str(),
        endpoint,
        "/ goes to base_url + mcp_endpoint, exactly"
    );
    assert_eq!(seen[0].method, http::Method::POST);
    assert_eq!(&seen[0].body[..], MCP_TOOLS_LIST.as_bytes());
    let rpc: serde_json::Value = serde_json::from_slice(&reply.body).expect("JSON-RPC");
    assert!(rpc["result"]["tools"].is_array(), "{rpc}");
    assert_eq!(conn.provider.0, "mcp_catalog");
    assert!(world.vendor.strays().is_empty());
    world.assert_no_canary_leaked();
}

/// A stateful MCP server (Streamable HTTP sessions, as Pipedrive's is:
/// 400 for anything but `initialize` without a session) connects: identify
/// opens a session with `initialize`, finishes the handshake and ends it.
/// A caller's own session then runs through the proxy, the server's
/// `mcp-session-id` reaching the caller and the caller's reaching the
/// server untouched, for a catalog server and one named by URL.
pub async fn a_stateful_mcp_server_connects_and_its_session_id_passes_through_the_proxy(
    imp: &dyn Implementation,
) {
    for mode in [modes::mcp_catalog(), modes::mcp_cimd()] {
        let mut mode = mode;
        mode.profile = mode.profile.mcp_sessions(true);
        let world = world(imp, vec![mode.clone()]).await;
        let ada = World::user("ada");
        let conn = world.connect_ok(&ada, &mode, "alice").await;
        let vendor = mode.profile.name.as_str();
        let stats = world.vendor.stats(vendor);
        assert_eq!(
            (stats.mcp_sessions_opened, stats.mcp_sessions_ended),
            (1, 1),
            "{}: identify opens one session and ends it",
            mode.name
        );

        let sent = world.vendor.requests().len();
        let session = world
            .mcp_session(&ada, &conn.id, &mode)
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", mode.name));
        let id = session
            .id
            .clone()
            .unwrap_or_else(|| panic!("{}: the server's session ID reaches the caller", mode.name));
        let rpc = sse_or_json(&session.tools.body);
        assert!(rpc["result"]["tools"].is_array(), "{}: {rpc}", mode.name);
        assert_eq!(session.ended.as_ref().map(|r| r.status.as_u16()), Some(204));
        let seen = &world.vendor.requests()[sent..];
        assert_eq!(seen.len(), 4, "{}: {seen:?}", mode.name);
        for s in &seen[1..] {
            assert_eq!(
                s.headers
                    .get(crate::vendor::MCP_SESSION_HEADER)
                    .and_then(|v| v.to_str().ok()),
                Some(id.as_str()),
                "{}: {} carries the session ID untouched",
                mode.name,
                s.method
            );
        }
        assert_eq!(world.vendor.stats(vendor).mcp_sessions_ended, 2);
        assert!(world.vendor.strays().is_empty());
        world.assert_no_canary_leaked();
    }
}

/// A JSON-RPC answer read from a JSON body, or from the first `data:` line
/// of an SSE one.
fn sse_or_json(body: &[u8]) -> serde_json::Value {
    let text = String::from_utf8_lossy(body);
    let json = text
        .lines()
        .find_map(|l| l.strip_prefix("data:"))
        .unwrap_or(&text);
    serde_json::from_str(json.trim()).unwrap_or_else(|e| panic!("not JSON-RPC ({e}): {text}"))
}

/// Disconnect deletes the connection whatever happened upstream, and its
/// result and the `Disconnected` event say what did: `revoked` (RFC 7009
/// answered 200), `failed` (the authorization server refused the client,
/// 401 `invalid_client`, as Todoist's and Atlassian's did), or
/// `not_revocable` (nothing sent: no `revocation_endpoint`, or a
/// `revoke_never` definition).
pub async fn disconnect_reports_whether_the_grant_was_revoked_upstream(imp: &dyn Implementation) {
    let never = {
        let text = format!(
            "{}hooks:\n  revoker: revoke_never\n",
            include_str!("../../fixtures/modes/oauth_code.yaml")
        );
        let def = crate::defs::parse(&text).expect("oauth_code with revoke_never");
        let resolved = crate::defs::resolve(&def, &[]).expect("resolves");
        let mut mode = modes::oauth_code();
        mode.profile = crate::Profile::from_def(&resolved).expect("a vendor plays it");
        mode.def = Some(def);
        mode.resolved = Some(resolved);
        mode
    };
    let mut no_endpoint = modes::mcp_cimd();
    no_endpoint.profile = no_endpoint.profile.mcp_revocation(false);
    let cases: [(Mode, bool, &str); 5] = [
        (modes::mcp_cimd(), false, "revoked"),
        (modes::mcp_cimd(), true, "failed"),
        (modes::oauth_pkce_rotating(), true, "failed"),
        (no_endpoint, false, "not_revocable"),
        (never, false, "not_revocable"),
    ];
    for (mode, refuse, want) in cases {
        let world = world(imp, vec![mode.clone()]).await;
        let ada = World::user("ada");
        let conn = world.connect_ok(&ada, &mode, "alice").await;
        let name = mode.profile.name.clone();
        world.vendor.controls(&name).refuse_revocations(refuse);
        let before = world.vendor.stats(&name);
        let outcome = world
            .service
            .disconnect(&ada, &conn.id)
            .await
            .unwrap_or_else(|e| panic!("{} ({want}): disconnect: {e:?}", mode.name));
        assert_eq!(outcome.as_str(), want, "{} refuse={refuse}", mode.name);
        let revoked = world.vendor.stats(&name).revocations - before.revocations;
        assert_eq!(revoked, usize::from(want == "revoked"), "{}", mode.name);
        assert_eq!(
            world.service.get(&ada, &conn.id).await,
            Err(Error::NotFound),
            "{}: deleted whatever happened upstream",
            mode.name
        );
        assert!(world.events.events().contains(&Event::Disconnected {
            user: ada.clone(),
            connection: conn.id.clone(),
            revoke: Some(outcome),
        }));
        world.assert_no_canary_leaked();
    }
}

/// A stored credential that will never open (its key gone, the seal
/// damaged) makes a call `NeedsReauth`, marks the connection needing
/// reauth once and tells Macro, so Macro stops showing it connected;
/// reconnecting the same account keeps its ConnectionId. A vault that
/// can't answer now (KMS throttled) is `Unavailable` and changes nothing.
pub async fn a_credential_that_wont_open_means_reauth_and_tells_macro(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let status_events = || {
        world
            .events
            .events()
            .into_iter()
            .filter(|e| matches!(e, Event::StatusChanged { .. }))
            .count()
    };

    world.vault.set_unavailable(true);
    let res = world.call_api(&ada, &conn.id, &mode).await;
    assert!(matches!(res, Err(Error::Unavailable)), "{res:?}");
    assert_eq!(world.stored(&conn.id).connection.status, Status::Active);
    assert_eq!(
        status_events(),
        0,
        "a retryable failure tells Macro nothing"
    );
    world.vault.set_unavailable(false);

    let row = world.stored(&conn.id);
    let swapped = connector_core::ports::outbound::ConnectionRepo::swap_sealed(
        &*world.connections,
        &ada,
        &conn.id,
        row.version,
        connector_core::model::Sealed(vec![1, 2, 3]),
        row.expires_at,
        row.issued_at,
    )
    .await;
    assert_eq!(swapped, Ok(true));
    for _ in 0..2 {
        let res = world.call_api(&ada, &conn.id, &mode).await;
        assert!(
            matches!(&res, Err(Error::NeedsReauth(id)) if *id == conn.id),
            "{res:?}"
        );
    }
    assert_eq!(
        world.stored(&conn.id).connection.status,
        Status::NeedsReauth
    );
    assert_eq!(status_events(), 1, "marked once");
    assert!(world.events.events().contains(&Event::StatusChanged {
        user: ada.clone(),
        connection: conn.id.clone(),
        status: Status::NeedsReauth,
    }));

    let again = world.connect_ok(&ada, &mode, "alice").await;
    assert_eq!(again.id, conn.id, "a reconnect keeps the ConnectionId");
    assert_eq!(again.status, Status::Active);
    let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
    assert_eq!(reply.status, 200);
    world.assert_no_canary_leaked();
}

/// An MCP server whose authorization server or identify tool says who
/// consented gives each account its own connection: its `id_token`, its
/// userinfo, or a definition's `identify.tool` (`get_me`). Two accounts are
/// two ConnectionIds labelled by account; the same account again keeps its
/// ConnectionId. Without any of them the account is still the server, so a
/// second account replaces the first on the same ConnectionId.
pub async fn an_mcp_server_that_names_the_account_gives_each_account_its_connection(
    imp: &dyn Implementation,
) {
    let with_tool = {
        let text = include_str!("../../fixtures/modes/mcp_catalog.yaml")
            .replace("account_id: /result/serverInfo/name", "account_id: /id")
            .replace(
                "label: /result/serverInfo/name",
                "label: /login\n  tool: { name: get_me }",
            );
        let def = crate::defs::parse(&text).expect("mcp_catalog with an identify tool");
        let resolved = crate::defs::resolve(&def, &[]).expect("resolves");
        let mut mode = modes::mcp_catalog();
        mode.profile = crate::Profile::from_def(&resolved).expect("a vendor plays it");
        mode.def = Some(def);
        mode.resolved = Some(resolved);
        mode
    };
    let mut id_token = modes::mcp_cimd();
    id_token.profile = id_token.profile.mcp_id_token(true);
    let mut userinfo = modes::mcp_dcr();
    userinfo.profile = userinfo.profile.mcp_userinfo(true);
    for mode in [id_token, userinfo, with_tool] {
        let world = world(imp, vec![mode.clone()]).await;
        let ada = World::user("ada");
        let alice = world.connect_ok(&ada, &mode, "alice").await;
        let bob = world.connect_ok(&ada, &mode, "bob").await;
        assert_eq!(
            (alice.account.id.0.as_str(), alice.account.label.as_str()),
            ("alice", "Alice"),
            "{}",
            mode.name
        );
        assert_eq!(bob.account.id.0, "bob", "{}", mode.name);
        assert_ne!(
            alice.id, bob.id,
            "{}: two accounts, two connections",
            mode.name
        );
        let again = world.connect_ok(&ada, &mode, "alice").await;
        assert_eq!(
            again.id, alice.id,
            "{}: the same account keeps its id",
            mode.name
        );
        let listed = world.service.list(&ada).await.expect("list");
        assert_eq!(listed.len(), 2, "{}: {listed:?}", mode.name);
        for conn in [&alice, &bob] {
            let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
            assert_eq!(reply.status, 200, "{}", mode.name);
        }
        assert!(world.vendor.strays().is_empty(), "{}", mode.name);
        world.assert_no_canary_leaked();
    }

    // Nothing names the account: it is the server, as before.
    let world = world(imp, vec![modes::mcp_cimd()]).await;
    let mode = world.mode("mcp_cimd").clone();
    let ada = World::user("ada");
    let alice = world.connect_ok(&ada, &mode, "alice").await;
    let bob = world.connect_ok(&ada, &mode, "bob").await;
    assert_eq!(alice.id, bob.id, "one connection per server");
    assert_eq!(
        Some(alice.account.label.as_str()),
        mode.profile.name.split('/').next()
    );
    world.assert_no_canary_leaked();
}

/// The proxy limits calls per connection and per user (token buckets on
/// the service's clock): past the burst a call is `RateLimited` with how
/// long to wait, reaches no vendor, and the bucket refills with time. A
/// refused connection costs the user nothing; other users have their own.
pub async fn the_proxy_rate_limits_each_connection_and_each_user(imp: &dyn Implementation) {
    use connector_core::service::{RateLimit, RateLimits};
    let mut env = crate::world::Env::new(SEED, PROD_ORIGIN, vec![modes::oauth_code()]);
    env.config.rate_limits = RateLimits {
        per_user: RateLimit {
            burst: 3,
            per_sec: 1,
        },
        per_connection: RateLimit {
            burst: 2,
            per_sec: 1,
        },
    };
    let world = World::build(imp, env).await;
    let mode = world.mode("oauth_code").clone();
    let (ada, ben) = (World::user("ada"), World::user("ben"));
    let a = world.connect_ok(&ada, &mode, "alice").await;
    let b = world.connect_ok(&ada, &mode, "bob").await;
    let c = world.connect_ok(&ben, &mode, "alice").await;
    let calls = || world.vendor.stats(&mode.profile.name).api_calls;
    let limited = Err(Error::RateLimited {
        retry_after_secs: 1,
    });

    let before = calls();
    for _ in 0..2 {
        assert_eq!(
            world.call_api(&ada, &a.id, &mode).await.map(|r| r.status),
            Ok(http::StatusCode::OK)
        );
    }
    let res = world.call_api(&ada, &a.id, &mode).await.map(|r| r.status);
    assert_eq!(res, limited.clone(), "the connection's burst is spent");
    assert_eq!(calls() - before, 2, "a limited call reaches no vendor");

    assert!(
        world.call_api(&ada, &b.id, &mode).await.is_ok(),
        "ada's third"
    );
    let res = world.call_api(&ada, &b.id, &mode).await.map(|r| r.status);
    assert_eq!(res, limited, "ada's burst is spent, whichever connection");
    assert!(
        world.call_api(&ben, &c.id, &mode).await.is_ok(),
        "ben has his own"
    );

    world.clock.advance(1);
    assert!(world.call_api(&ada, &a.id, &mode).await.is_ok(), "refilled");
    world.assert_no_canary_leaked();
}

/// The parent and its alias: the alias's vendor is the parent's.
async fn alias_world(imp: &dyn Implementation) -> (World, Mode, Mode) {
    let world = world(
        imp,
        vec![modes::oauth_pkce_rotating(), modes::oauth_alias()],
    )
    .await;
    let parent = world.mode("oauth_pkce_rotating").clone();
    let alias = world.mode("oauth_alias").clone();
    assert_eq!(alias.profile.name, parent.profile.name);
    (world, parent, alias)
}

/// An alias connects with its parents oauth app and is its own provider.
pub async fn an_alias_connects_with_its_parents_oauth_app_and_is_its_own_provider(
    imp: &dyn Implementation,
) {
    let (world, parent, alias) = alias_world(imp).await;
    let parent_id = def(&parent).id.clone();
    let alias_id = alias.def.as_ref().expect("a definition").id.clone();
    // Secrets live only under the parent: the catalog must reach the
    // parent's app through the alias.
    assert_eq!(
        world.secrets.ids(),
        vec![parent_id],
        "an alias that inherits connect has no secrets of its own"
    );
    let client = world.installed[&parent.profile.name]
        .clients
        .clone()
        .expect("the parent's OAuth app")
        .current;

    let ada = World::user("ada");
    let at = world.to_vendor(&ada, &alias, "alice").await;
    let q = query(&at.url);
    assert_eq!(
        q.get("client_id"),
        Some(&client.id.0),
        "the parent's client ID"
    );
    assert_eq!(
        q.get("redirect_uri").map(String::as_str),
        Some(world.callback.as_str()),
        "the same redirect URI"
    );
    let before = world.vendor.stats(&parent.profile.name);
    let sent = world.vendor.requests().len();
    let back = world
        .consent_at_vendor(&at, &approve("alice"))
        .expect("the parent's consent page takes it");
    let screen = world.arrive(back).await;
    assert!(matches!(screen, Ok(Screen::Done { .. })), "{screen:?}");
    let after = world.vendor.stats(&parent.profile.name);
    assert_eq!(after.code_exchanges, before.code_exchanges + 1);
    let exchanges: Vec<Seen> = world.vendor.requests()[sent..]
        .iter()
        .filter(|s| {
            url::form_urlencoded::parse(&s.body)
                .any(|(k, v)| k == "grant_type" && v == "authorization_code")
        })
        .cloned()
        .collect();
    assert_eq!(exchanges.len(), 1);
    assert_eq!(
        token_client(&exchanges[0]),
        Some(client.id.clone()),
        "the code exchange authenticates as the parent's client"
    );
    let conn = match world.outcome(&ada, &at.session.id).await {
        Ok(SessionOutcome::Connected(c)) => c,
        other => panic!("expected Connected, got {other:?}"),
    };
    assert_eq!(conn.provider, alias_id, "the connection is the alias's");
    assert_eq!(world.stored(&conn.id).client, Some(client.id.clone()));
    world.assert_no_canary_leaked();
}

/// An alias calls go under its own base url.
pub async fn an_alias_calls_go_under_its_own_base_url(imp: &dyn Implementation) {
    let (world, parent, alias) = alias_world(imp).await;
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &alias, "alice").await;
    let base = api_def(&alias).base_url.trim_end_matches('/').to_owned();
    assert_ne!(
        base,
        api_def(&parent).base_url.trim_end_matches('/'),
        "the alias names its own base URL"
    );
    for path in ["/users/me/messages?q=x", "/users/me/profile"] {
        let req = http::Request::get(path)
            .body(bytes::Bytes::new())
            .expect("request");
        let sent = world.vendor.requests().len();
        let reply = world.call(&ada, &conn.id, req).await.expect("call");
        assert_eq!(reply.status, 200, "{path}");
        let seen = &world.vendor.requests()[sent..];
        assert_eq!(seen.len(), 1, "{path}: {seen:?}");
        assert_eq!(seen[0].url.as_str(), format!("{base}{path}"), "{path}");
    }
    // The parent's connections still go under the parent's base URL.
    let theirs = world.connect_ok(&ada, &parent, "alice").await;
    let sent = world.vendor.requests().len();
    let reply = world
        .call_api(&ada, &theirs.id, &parent)
        .await
        .expect("call");
    assert_eq!(reply.status, 200);
    let seen = &world.vendor.requests()[sent..];
    assert!(
        seen.iter().all(|s| !s.url.as_str().starts_with(&base)),
        "{seen:?}"
    );
    assert!(world.vendor.strays().is_empty());
    world.assert_no_canary_leaked();
}

/// Declined consent fails the session and lands with only the session id.
pub async fn declined_consent_fails_the_session_and_lands_with_only_the_session_id(
    imp: &dyn Implementation,
) {
    let world = world(imp, modes::all()).await;
    let ada = World::user("ada");
    for mode in world.modes.clone() {
        if !caps(mode.name).consent_page {
            continue; // a form has no consent page to decline
        }
        // A form asked first (a shop) is filled; the user denies on the
        // vendor's page.
        let (at, screen) = world.decline_by_hand(&ada, &mode).await;
        match &screen {
            Ok(Screen::Done { redirect }) => {
                assert_lands_with_only_the_session(redirect, &parse(WEB_CALLBACK), &at.session.id);
                assert_eq!(
                    query(redirect).get(CONFIRM_PARAM),
                    None,
                    "mode {}: a failed flow has nothing to confirm",
                    mode.name
                );
            }
            other => panic!(
                "mode {}: a decline still ends on Macro's callback, got {other:?}",
                mode.name
            ),
        }
        let outcome = world.outcome(&ada, &at.session.id).await;
        assert!(
            matches!(&outcome, Ok(SessionOutcome::Failed { reason }) if !reason.is_empty()),
            "mode {}: expected Failed with a reason, got {outcome:?}",
            mode.name
        );
        assert_eq!(
            world.vendor.stats(&mode.profile.name).code_exchanges,
            0,
            "mode {}",
            mode.name
        );
    }
    assert!(world.connections.rows().is_empty());
    assert_eq!(connected_events(&world), 0);
    world.assert_no_canary_leaked();
}

/// An expired session refuses the page and reports expired.
pub async fn an_expired_session_refuses_the_page_and_reports_expired(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let session = world.begin(&ada, &mode).await.expect("begin");
    assert_eq!(session.expires_at, T0 + world.config.session_ttl_secs);

    world.clock.advance(world.config.session_ttl_secs + 1);
    let screen = world.open(&session.id).await;
    assert!(is_refused(&screen), "an expired session's page: {screen:?}");
    let run = world
        .run_session(&ada, &mode, &session, &approve("alice"))
        .await;
    assert!(
        matches!(run.landing, Err(BrowserError::Service(_))),
        "a browser on an expired session: {:?}",
        run.landing
    );
    assert!(
        matches!(run.outcome, Ok(SessionOutcome::Expired)),
        "outcome: {:?}",
        run.outcome
    );
    assert!(
        world.vendor.requests().is_empty(),
        "nothing reached the vendor"
    );
    assert!(world.connections.rows().is_empty());
    world.assert_no_canary_leaked();
}

/// A finished session refuses its page and a replayed callback.
pub async fn a_finished_session_refuses_its_page_and_a_replayed_callback(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let (at, back, screen) = world.connect_by_hand(&ada, &mode, "alice").await;
    match &screen {
        Ok(Screen::Done { redirect }) => {
            assert_lands_with_only_the_session(redirect, &parse(WEB_CALLBACK), &at.session.id)
        }
        other => panic!("expected the flow to end, got {other:?}"),
    }
    let conn = match world.outcome(&ada, &at.session.id).await {
        Ok(SessionOutcome::Connected(c)) => c,
        other => panic!("expected Connected, got {other:?}"),
    };
    let exchanges = world.vendor.stats(&mode.profile.name).code_exchanges;
    assert_eq!(exchanges, 1);

    let reopened = world.open(&at.session.id).await;
    assert!(
        is_refused(&reopened),
        "reopening a finished session: {reopened:?}"
    );
    let replayed = world.arrive(back.clone()).await;
    assert!(
        is_refused(&replayed),
        "replaying the callback: {replayed:?}"
    );
    let run = world
        .run_session(&ada, &mode, &at.session, &approve("alice"))
        .await;
    assert!(
        matches!(run.landing, Err(BrowserError::Service(_))),
        "running a finished session again: {:?}",
        run.landing
    );

    assert_eq!(
        world.vendor.stats(&mode.profile.name).code_exchanges,
        exchanges,
        "a replayed callback never exchanges a code"
    );
    match world.outcome(&ada, &at.session.id).await {
        Ok(SessionOutcome::Connected(c)) => assert_eq!(c, conn, "the first finish stands"),
        other => panic!("expected Connected to stand, got {other:?}"),
    }
    assert_eq!(world.service.list(&ada).await, Ok(vec![conn]));
    assert_eq!(connected_events(&world), 1);
    world.assert_no_canary_leaked();
}

/// Another user cannot read a session.
pub async fn another_user_cannot_read_a_session(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let (ada, ben) = (World::user("ada"), World::user("ben"));
    let session = world.begin(&ada, &mode).await.expect("begin");
    assert!(matches!(
        world.outcome(&ben, &session.id).await,
        Err(Error::NotFound)
    ));
    let run = world
        .run_session(&ada, &mode, &session, &approve("alice"))
        .await;
    run.connected();
    assert!(
        matches!(world.outcome(&ben, &session.id).await, Err(Error::NotFound)),
        "a finished session is still only its user's"
    );
    world.assert_no_canary_leaked();
}

/// Begin refuses a callback url off the registered origins.
pub async fn begin_refuses_a_callback_url_off_the_registered_origins(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    for bad in [
        "https://evil.example/app/connections/done",
        "https://macro.com.evil.example/app/connections/done",
        "https://app.macro.com/app/connections/done",
        "http://macro.com/app/connections/done",
        "https://macro.com:8443/app/connections/done",
    ] {
        let opts = ConnectOptions {
            scopes: vec![],
            callback_url: parse(bad),
        };
        let res = world.begin_with(&ada, mode.target.clone(), opts).await;
        assert!(
            matches!(res, Err(Error::Invalid(_))),
            "{bad}: expected Invalid, got {res:?}"
        );
    }
    assert!(world.sessions.sessions().is_empty(), "no session was made");

    let elsewhere = ConnectOptions {
        scopes: vec![],
        callback_url: parse("https://macro.com/app/elsewhere?tab=apps"),
    };
    let res = world.begin_with(&ada, mode.target.clone(), elsewhere).await;
    assert!(res.is_ok(), "any path on a registered origin: {res:?}");
}

/// Begin for an unknown provider is not found.
pub async fn begin_for_an_unknown_provider_is_not_found(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let ada = World::user("ada");
    let res = world
        .begin_with(
            &ada,
            ConnectTarget::Provider(ProviderId("no-such-app".into())),
            world.options(),
        )
        .await;
    assert!(matches!(res, Err(Error::NotFound)), "{res:?}");
    assert!(world.sessions.sessions().is_empty());
}

/// A 401 on a live call refreshes once and retries once.
pub async fn a_401_on_a_live_call_refreshes_once_and_retries_once(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let name = &mode.profile.name;

    world.vendor.controls(name).expire_tokens();
    let before = world.vendor.stats(name);
    let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
    assert_eq!(reply.status, 200, "the retry's answer is passed on");
    let after = world.vendor.stats(name);
    assert_eq!(after.refused_calls - before.refused_calls, 1, "one 401");
    assert_eq!(after.refreshes - before.refreshes, 1, "one refresh");
    assert_eq!(after.api_calls - before.api_calls, 1, "one retry, answered");
    assert_eq!(world.stored(&conn.id).connection.status, Status::Active);
    world.assert_no_canary_leaked();
}

/// A 401 that survives a good refresh is the vendor refusing that request,
/// not the grant (which just renewed): the caller gets the vendor's 401,
/// and the connection stays active.
pub async fn a_401_that_survives_a_good_refresh_is_the_vendors_answer_not_reauth(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let name = &mode.profile.name;

    world
        .vendor
        .controls(name)
        .misbehave(Misbehave::Unauthorized);
    let before = world.vendor.stats(name);
    let reply = world
        .call_api(&ada, &conn.id, &mode)
        .await
        .expect("the vendor's answer");
    assert_eq!(reply.status, 401);
    let after = world.vendor.stats(name);
    assert_eq!(after.refreshes - before.refreshes, 1, "exactly one refresh");
    // The vendor answers both with a live token, then 401s anyway.
    assert_eq!(
        after.api_calls - before.api_calls,
        2,
        "the call and its one retry"
    );
    assert_eq!(world.stored(&conn.id).connection.status, Status::Active);
    assert!(
        !world
            .events
            .events()
            .iter()
            .any(|e| matches!(e, Event::StatusChanged { .. })),
        "no status change"
    );

    world.vendor.controls(name).behave();
    let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
    assert_eq!(reply.status, 200, "the connection still works");
    world.assert_no_canary_leaked();
}

/// An MCP server that refuses a session's `DELETE` with a good token (as
/// Coda's does) while it answers every `POST`: each `DELETE` gets the
/// server's 401, the connection stays active, and calls keep working.
pub async fn an_mcp_delete_refused_with_a_good_token_leaves_the_connection_alone(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::mcp_catalog()]).await;
    let mode = world.mode("mcp_catalog").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let name = &mode.profile.name;

    world
        .vendor
        .controls(name)
        .misbehave(Misbehave::UnauthorizedOn(http::Method::DELETE));
    for round in 1..=2 {
        let reply = world
            .call_api(&ada, &conn.id, &mode)
            .await
            .expect("tools/list");
        assert_eq!(reply.status, 200, "round {round}: a POST is answered");
        let delete = http::Request::delete("/")
            .header("mcp-session-id", "s-1")
            .body(bytes::Bytes::new())
            .expect("request");
        let reply = world
            .call(&ada, &conn.id, delete)
            .await
            .expect("the server's answer");
        assert_eq!(reply.status, 401, "round {round}: the DELETE's own answer");
        assert_eq!(
            world.stored(&conn.id).connection.status,
            Status::Active,
            "round {round}"
        );
    }
    assert!(
        !world
            .events
            .events()
            .iter()
            .any(|e| matches!(e, Event::StatusChanged { .. })),
        "no status change"
    );
    world.assert_no_canary_leaked();
}

/// A refresh refused with invalid grant means reauth and tells macro.
pub async fn a_refresh_refused_with_invalid_grant_means_reauth_and_tells_macro(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let name = &mode.profile.name;

    world.vendor.controls(name).revoke("alice");
    let expires_at = world.stored(&conn.id).expires_at.expect("expires");
    world.clock.set(expires_at + 1);
    let before = world.vendor.stats(name);
    let res = world.call_api(&ada, &conn.id, &mode).await;
    assert!(
        matches!(&res, Err(Error::NeedsReauth(id)) if *id == conn.id),
        "{res:?}"
    );
    let after = world.vendor.stats(name);
    assert_eq!(after.refused_refreshes - before.refused_refreshes, 1);
    assert_eq!(
        after.api_calls, before.api_calls,
        "an expired token isn't sent"
    );
    assert_eq!(
        after.refused_calls, before.refused_calls,
        "an expired token isn't sent"
    );
    assert_eq!(
        world.service.get(&ada, &conn.id).await.map(|c| c.status),
        Ok(Status::NeedsReauth)
    );
    assert!(world.events.events().contains(&Event::StatusChanged {
        user: ada.clone(),
        connection: conn.id.clone(),
        status: Status::NeedsReauth,
    }));
    world.assert_no_canary_leaked();
}

/// An outage is not a revocation: nothing about the connection changes.
fn assert_unchanged(world: &World, conn_status: Status) {
    assert!(
        world
            .connections
            .rows()
            .iter()
            .all(|r| r.connection.status == conn_status),
        "status changed during an outage"
    );
    assert!(
        !world
            .events
            .events()
            .iter()
            .any(|e| matches!(e, Event::StatusChanged { .. })),
        "Macro was told of a status change during an outage"
    );
}

/// `invalid_client` means Macro's own client secret is wrong, not the
/// user's grant: treating it as a revocation would flip every user of the
/// provider to `NeedsReauth` at once. Only `invalid_grant` means revoked.
pub async fn a_refresh_refused_with_invalid_client_is_unavailable_and_changes_nothing(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let name = &mode.profile.name;

    world.vendor.controls(name).rotate_client_secret();
    let expires_at = world.stored(&conn.id).expires_at.expect("expires");
    world.clock.set(expires_at + 1);
    let before = world.vendor.stats(name);
    let res = world.call_api(&ada, &conn.id, &mode).await;
    assert!(matches!(res, Err(Error::Unavailable)), "{res:?}");
    let after = world.vendor.stats(name);
    assert_eq!(after.refreshes, before.refreshes, "no refresh was served");
    assert_eq!(
        after.api_calls, before.api_calls,
        "an expired token isn't sent"
    );
    assert_unchanged(&world, Status::Active);

    let swept = world.service.refresh_due(600, 10).await;
    assert_eq!(swept, Ok(0), "a refused refresh isn't counted as refreshed");
    assert_eq!(
        world.service.get(&ada, &conn.id).await.map(|c| c.status),
        Ok(Status::Active)
    );
    assert_unchanged(&world, Status::Active);
    world.assert_no_canary_leaked();
}

/// A vendor that refuses connections is unavailable and changes nothing.
pub async fn a_vendor_that_refuses_connections_is_unavailable_and_changes_nothing(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let controls = world.vendor.controls(&mode.profile.name);

    controls.down(Down::Refused);
    let res = world.call_api(&ada, &conn.id, &mode).await;
    assert!(matches!(res, Err(Error::Unavailable)), "{res:?}");
    assert_unchanged(&world, Status::Active);

    controls.up();
    let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
    assert_eq!(reply.status, 200);
    world.assert_no_canary_leaked();
}

/// A refresh during an outage is unavailable not reauth.
pub async fn a_refresh_during_an_outage_is_unavailable_not_reauth(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let controls = world.vendor.controls(&mode.profile.name);
    let expires_at = world.stored(&conn.id).expires_at.expect("expires");
    world.clock.set(expires_at + 1);

    for down in [Down::Unavailable503, Down::Refused] {
        controls.down(down);
        let res = world.call_api(&ada, &conn.id, &mode).await;
        assert!(matches!(res, Err(Error::Unavailable)), "{down:?}: {res:?}");
        assert_unchanged(&world, Status::Active);
    }

    controls.up();
    let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
    assert_eq!(reply.status, 200);
    assert_eq!(world.vendor.stats(&mode.profile.name).refreshes, 1);
    world.assert_no_canary_leaked();
}

/// A provider 503 on a call is its answer passed through.
pub async fn a_provider_503_on_a_call_is_its_answer_passed_through(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    world
        .vendor
        .controls(&mode.profile.name)
        .down(Down::Unavailable503);
    let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
    assert_eq!(reply.status, 503);
    assert_unchanged(&world, Status::Active);
    world.assert_no_canary_leaked();
}

/// A 429 is rate limited with its retry after.
pub async fn a_429_is_rate_limited_with_its_retry_after(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let name = &mode.profile.name;
    world
        .vendor
        .controls(name)
        .misbehave(Misbehave::TooManyRequests {
            retry_after_secs: 42,
        });
    let res = world.call_api(&ada, &conn.id, &mode).await;
    assert!(
        matches!(
            res,
            Err(Error::RateLimited {
                retry_after_secs: 42
            })
        ),
        "{res:?}"
    );
    assert_eq!(world.vendor.stats(name).refreshes, 0);
    assert_unchanged(&world, Status::Active);
    world.assert_no_canary_leaked();
}

/// Slack ok false errors are read from the body.
pub async fn slack_ok_false_errors_are_read_from_the_body(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::nested_token()]).await;
    let mode = world.mode("nested_token").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let controls = world.vendor.controls(&mode.profile.name);

    controls.misbehave(Misbehave::SlackOkFalse("missing_scope".into()));
    let res = world.call_api(&ada, &conn.id, &mode).await;
    assert!(
        matches!(res, Err(Error::MissingScope { .. })),
        "missing_scope: {res:?}"
    );

    controls.misbehave(Misbehave::SlackOkFalse("ratelimited".into()));
    let res = world.call_api(&ada, &conn.id, &mode).await;
    assert!(
        matches!(res, Err(Error::RateLimited { .. })),
        "ratelimited: {res:?}"
    );

    controls.misbehave(Misbehave::SlackOkFalse("channel_not_found".into()));
    let reply = world.call_api(&ada, &conn.id, &mode).await;
    assert!(
        matches!(&reply, Ok(r) if r.status == 200),
        "any other error is Slack's answer to the call: {reply:?}"
    );
    assert_eq!(world.stored(&conn.id).connection.status, Status::Active);

    controls.misbehave(Misbehave::SlackOkFalse("invalid_auth".into()));
    let res = world.call_api(&ada, &conn.id, &mode).await;
    assert!(
        matches!(&res, Err(Error::NeedsReauth(id)) if *id == conn.id),
        "invalid_auth: {res:?}"
    );
    assert_eq!(
        world.stored(&conn.id).connection.status,
        Status::NeedsReauth
    );
    assert!(world.events.events().contains(&Event::StatusChanged {
        user: ada.clone(),
        connection: conn.id.clone(),
        status: Status::NeedsReauth,
    }));
    world.assert_no_canary_leaked();
}

/// A google 403 rate limit exceeded is rate limited not reauth.
pub async fn a_google_403_rate_limit_exceeded_is_rate_limited_not_reauth(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let name = &mode.profile.name;
    world
        .vendor
        .controls(name)
        .misbehave(Misbehave::GoogleRateLimit);
    let res = world.call_api(&ada, &conn.id, &mode).await;
    assert!(matches!(res, Err(Error::RateLimited { .. })), "{res:?}");
    assert_eq!(world.vendor.stats(name).refreshes, 0);
    assert_unchanged(&world, Status::Active);
    world.assert_no_canary_leaked();
}

/// Insufficient scope is missing scope with the challenged scopes.
pub async fn insufficient_scope_is_missing_scope_with_the_challenged_scopes(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::mcp_cimd(), modes::oauth_code()]).await;
    let ada = World::user("ada");
    for name in ["mcp_cimd", "oauth_code"] {
        let mode = world.mode(name).clone();
        let conn = world.connect_ok(&ada, &mode, "alice").await;
        world
            .vendor
            .controls(&mode.profile.name)
            .misbehave(Misbehave::InsufficientScope(vec![
                "files:write".into(),
                "files:read".into(),
            ]));
        let res = world.call_api(&ada, &conn.id, &mode).await;
        assert_eq!(
            res.map(|r| r.status),
            Err(Error::MissingScope {
                needed: vec![Scope("files:write".into()), Scope("files:read".into())]
            }),
            "mode {name}"
        );
        assert_eq!(
            world.stored(&conn.id).connection.status,
            Status::Active,
            "mode {name}"
        );
    }
    world.assert_no_canary_leaked();
}

/// A stalled body still returns the head then streams.
pub async fn a_stalled_body_still_returns_the_head_then_streams(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    world
        .vendor
        .controls(&mode.profile.name)
        .stream(StreamMode::Stall);

    let call = world.call_raw(&ada, &conn.id, crate::world::call::api_request(&mode));
    let res = tokio::time::timeout(std::time::Duration::from_secs(60), call)
        .await
        .expect("the head comes back without waiting for the body")
        .expect("call");
    assert_eq!(res.status(), 200);
    let body = crate::world::call::read(res);
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(60), body)
            .await
            .is_err(),
        "the stalled body never completes"
    );
}

/// A body that breaks mid stream reaches the caller broken.
pub async fn a_body_that_breaks_mid_stream_reaches_the_caller_broken(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    world
        .vendor
        .controls(&mode.profile.name)
        .stream(StreamMode::BreakAfter(3));
    let reply = world
        .call_api(&ada, &conn.id, &mode)
        .await
        .expect("the head is fine");
    assert_eq!(reply.status, 200);
    assert!(
        reply.broke.is_some(),
        "a cut body must not look complete: {reply:?}"
    );
    assert!(reply.body.len() <= 3);
}

/// The client ID a token request authenticated as: Basic, else the form's.
fn token_client(seen: &Seen) -> Option<ClientId> {
    if let Some(basic) = seen
        .headers
        .get(http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Basic "))
    {
        let decoded = String::from_utf8(STANDARD.decode(basic).ok()?).ok()?;
        return decoded
            .split_once(':')
            .map(|(id, _)| ClientId(id.to_owned()));
    }
    url::form_urlencoded::parse(&seen.body)
        .find(|(k, _)| k == "client_id")
        .map(|(_, v)| ClientId(v.into_owned()))
}

fn is_refresh(seen: &Seen) -> bool {
    url::form_urlencoded::parse(&seen.body).any(|(k, v)| k == "grant_type" && v == "refresh_token")
}

/// A grant made on a retired client refreshes with that client.
pub async fn a_grant_made_on_a_retired_client_refreshes_with_that_client(imp: &dyn Implementation) {
    let mut mode = modes::oauth_pkce_rotating();
    mode.profile = mode.profile.retired_clients(1);
    let world = world(imp, vec![mode.clone()]).await;
    let clients = world.installed[&mode.profile.name]
        .clients
        .clone()
        .expect("an OAuth vendor installs clients");
    let retired = clients.retired.first().expect("one retired client").clone();
    assert_ne!(retired.id, clients.current.id);
    let ada = World::user("ada");

    // A grant the old service made on the client that is retired now.
    let conn = world.legacy_grant(&ada, &mode, "alice", &retired).await;
    let expires_at = world.stored(&conn.id).expires_at.expect("expires");
    world.clock.set(expires_at + 1);
    let sent = world.vendor.requests().len();
    let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
    assert_eq!(reply.status, 200);

    let stats = world.vendor.stats(&mode.profile.name);
    assert_eq!((stats.refreshes, stats.refused_refreshes), (1, 0));
    let refreshes: Vec<Seen> = world.vendor.requests()[sent..]
        .iter()
        .filter(|s| is_refresh(s))
        .cloned()
        .collect();
    assert_eq!(refreshes.len(), 1);
    assert_eq!(
        token_client(&refreshes[0]),
        Some(retired.id.clone()),
        "the refresh authenticates as the client that issued the grant"
    );
    assert_eq!(world.stored(&conn.id).client, Some(retired.id.clone()));

    // New grants use the current client.
    let at = world.to_vendor(&World::user("ben"), &mode, "bob").await;
    assert_eq!(query(&at.url).get("client_id"), Some(&clients.current.id.0));
    world.assert_no_canary_leaked();
}

/// Mcp cimd uses the metadata document url as client id.
pub async fn mcp_cimd_uses_the_metadata_document_url_as_client_id(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::mcp_cimd()]).await;
    let mode = world.mode("mcp_cimd").clone();
    let ada = World::user("ada");
    let at = world.to_vendor(&ada, &mode, "alice").await;
    let q = query(&at.url);
    assert_eq!(
        q.get("client_id").map(String::as_str),
        Some("https://connect.macro.com/v1/oauth/client-metadata.json")
    );
    assert_eq!(
        q.get("redirect_uri").map(String::as_str),
        Some("https://connect.macro.com/v1/oauth/callback")
    );
    assert_eq!(
        q.get("code_challenge_method").map(String::as_str),
        Some("S256")
    );
    assert!(
        q.contains_key("resource"),
        "RFC 8707 resource on the authorize request"
    );

    let back = world
        .consent_at_vendor(&at, &approve("alice"))
        .expect("the authorization server takes the CIMD client");
    let screen = world.arrive(back).await;
    assert!(matches!(screen, Ok(Screen::Done { .. })), "{screen:?}");
    assert!(matches!(
        world.outcome(&ada, &at.session.id).await,
        Ok(SessionOutcome::Connected(_))
    ));
    let stats = world.vendor.stats(&mode.profile.name);
    assert!(
        stats.metadata_fetches >= 1,
        "the server fetched the document"
    );
    assert_eq!(stats.registrations, 0, "CIMD needs no registration");
    world.assert_no_canary_leaked();
}

/// Mcp dcr registers once and a second user reuses the client.
pub async fn mcp_dcr_registers_once_and_a_second_user_reuses_the_client(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::mcp_dcr()]).await;
    let mode = world.mode("mcp_dcr").clone();
    let (ada, ben) = (World::user("ada"), World::user("ben"));

    let first = world.to_vendor(&ada, &mode, "alice").await;
    let back = world
        .consent_at_vendor(&first, &approve("alice"))
        .expect("consent");
    assert!(matches!(world.arrive(back).await, Ok(Screen::Done { .. })));
    let second = world.to_vendor(&ben, &mode, "bob").await;
    let back = world
        .consent_at_vendor(&second, &approve("bob"))
        .expect("consent");
    assert!(matches!(world.arrive(back).await, Ok(Screen::Done { .. })));

    assert_eq!(world.vendor.stats(&mode.profile.name).registrations, 1);
    let ids = [query(&first.url), query(&second.url)].map(|q| q.get("client_id").cloned());
    assert!(ids[0].is_some());
    assert_eq!(
        ids[0], ids[1],
        "both users' flows use the one registered client"
    );
    for (user, at) in [(&ada, &first), (&ben, &second)] {
        let conn = match world.outcome(user, &at.session.id).await {
            Ok(SessionOutcome::Connected(c)) => c,
            other => panic!("expected Connected, got {other:?}"),
        };
        let reply = world.call_api(user, &conn.id, &mode).await.expect("call");
        assert_eq!(reply.status, 200);
    }
    world.assert_no_canary_leaked();
}

/// A typed api key identify rejects never becomes a connection.
pub async fn a_typed_api_key_identify_rejects_never_becomes_a_connection(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::api_key()]).await;
    let mode = world.mode("api_key").clone();
    let ada = World::user("ada");
    let key_field = match connect_def(&mode) {
        ConnectDef::Form { fields, .. } => fields
            .iter()
            .find(|f| f.secret)
            .expect("a secret field")
            .name
            .clone(),
        other => panic!("api_key is a form, got {other:?}"),
    };
    let session = world.begin(&ada, &mode).await.expect("begin");
    let fields = match world.open(&session.id).await {
        Ok(Screen::Step(Step::Form(fields))) => fields,
        other => panic!("expected the key form, got {other:?}"),
    };
    let typed: BTreeMap<String, String> = fields
        .iter()
        .filter(|f| f.name != key_field)
        .map(|f| {
            let v = world.vendor.typed(&mode.profile.name, "alice", &f.name);
            (f.name.clone(), v.expect("the vendor knows the field"))
        })
        .collect();
    let form = |key: &str| -> Vec<(String, String)> {
        let mut values: Vec<(String, String)> = typed.clone().into_iter().collect();
        values.push((key_field.clone(), key.to_owned()));
        values
    };

    let wrong = world.canaries.mint("mistyped_key");
    let values = form(&wrong);
    let refs: Vec<(&str, &str)> = values
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    match world.submit(&session.id, &refs).await {
        Ok(Screen::Step(Step::Form(again))) => {
            let field = again
                .iter()
                .find(|f| f.name == key_field)
                .expect("the key field is shown again");
            assert!(
                field.note.as_deref().is_some_and(|n| !n.trim().is_empty()),
                "the form says why the key was refused: {field:?}"
            );
        }
        other => panic!("expected the form again, got {other:?}"),
    }
    assert!(
        world.vendor.stats(&mode.profile.name).refused_calls >= 1,
        "identify tried it"
    );
    assert!(
        world.connections.rows().is_empty(),
        "a rejected key is never stored"
    );
    assert_eq!(connected_events(&world), 0);
    assert!(matches!(
        world.outcome(&ada, &session.id).await,
        Ok(SessionOutcome::Pending)
    ));

    let right = world
        .vendor
        .typed(&mode.profile.name, "alice", &key_field)
        .expect("alice's key");
    let values = form(&right);
    let refs: Vec<(&str, &str)> = values
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    match world.submit(&session.id, &refs).await {
        Ok(Screen::Done { redirect }) => {
            assert_lands_with_only_the_session(&redirect, &parse(WEB_CALLBACK), &session.id)
        }
        other => panic!("expected the flow to end, got {other:?}"),
    }
    assert!(matches!(
        world.outcome(&ada, &session.id).await,
        Ok(SessionOutcome::Connected(_))
    ));
    world.assert_no_canary_leaked();
}

/// The scopes the definition asks for by default.
fn default_scopes(mode: &Mode) -> Vec<Scope> {
    match connect_def(mode) {
        ConnectDef::Oauth2Code { scopes, .. } => scopes.clone(),
        other => panic!("mode {} is not OAuth code: {other:?}", mode.name),
    }
}

/// The `scope` parameter of an authorize URL, split.
fn requested_scopes(at: &AtVendor) -> Vec<Scope> {
    query(&at.url)
        .get("scope")
        .map(|s| s.split(' ').map(|s| Scope(s.to_owned())).collect())
        .unwrap_or_default()
}

/// The scopes the user granted are stored not the ones asked for.
pub async fn the_scopes_the_user_granted_are_stored_not_the_ones_asked_for(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let at = world.to_vendor(&ada, &mode, "alice").await;
    let mut asked = requested_scopes(&at);
    asked.sort();
    let mut defaults = default_scopes(&mode);
    defaults.sort();
    assert_eq!(asked, defaults, "no scopes given: the definition's");
    assert!(defaults.len() > 1);

    // The user approves only `openid` on the vendor's page.
    let back = world
        .consent_at_vendor(
            &at,
            &Consent::ApproveScopes {
                account: "alice".into(),
                scopes: vec!["openid".into()],
            },
        )
        .expect("consent");
    let screen = world.arrive(back).await;
    assert!(matches!(screen, Ok(Screen::Done { .. })), "{screen:?}");
    let conn = match world.outcome(&ada, &at.session.id).await {
        Ok(SessionOutcome::Connected(c)) => c,
        other => panic!("expected Connected, got {other:?}"),
    };
    let granted = vec![Scope("openid".into())];
    assert_eq!(conn.scopes, granted, "the session reports what was granted");
    assert_eq!(
        world.service.get(&ada, &conn.id).await.map(|c| c.scopes),
        Ok(granted.clone())
    );
    assert_eq!(world.stored(&conn.id).connection.scopes, granted);
    assert_eq!(world.events.events(), vec![Event::Connected(conn)]);
    world.assert_no_canary_leaked();
}

/// Scopes are the caller's, else the definition's: given scopes replace
/// the defaults on the authorize request, exactly.
pub async fn the_callers_scopes_reach_the_vendor_exactly(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let gmail = Scope("https://www.googleapis.com/auth/gmail.readonly".into());
    let opts = ConnectOptions {
        scopes: vec![gmail.clone()],
        callback_url: parse(WEB_CALLBACK),
    };
    let session = world
        .begin_with(&ada, mode.target.clone(), opts)
        .await
        .expect("begin");
    let url = match world.open(&session.id).await {
        Ok(Screen::Step(Step::Redirect(url))) => url,
        other => panic!("expected a redirect to the vendor, got {other:?}"),
    };
    assert_eq!(
        query(&url).get("scope"),
        Some(&gmail.0),
        "the authorize request asks for exactly the caller's scope"
    );
    let at = AtVendor { session, url };
    let back = world
        .consent_at_vendor(&at, &approve("alice"))
        .expect("consent");
    assert!(matches!(world.arrive(back).await, Ok(Screen::Done { .. })));
    match world.outcome(&ada, &at.session.id).await {
        Ok(SessionOutcome::Connected(c)) => assert_eq!(c.scopes, vec![gmail]),
        other => panic!("expected Connected, got {other:?}"),
    }
    world.assert_no_canary_leaked();
}

/// A scope with a space in it would smuggle in a second scope.
pub async fn a_scope_with_a_space_is_refused_at_begin(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let opts = ConnectOptions {
        scopes: vec![Scope("openid email".into())],
        callback_url: parse(WEB_CALLBACK),
    };
    let res = world.begin_with(&ada, mode.target.clone(), opts).await;
    assert!(matches!(res, Err(Error::Invalid(_))), "{res:?}");
    assert!(world.sessions.sessions().is_empty(), "no session was made");
    assert!(world.vendor.requests().is_empty(), "nothing was sent");
}
