//! Security invariants: no credential ever leaves the core, and no user
//! reaches another's connection.
//!
//! Every fake secret is a canary. After full journeys of every auth mode,
//! nothing that left the core (errors, events, audit entries, `Debug` of
//! every returned value, hosted-page screens, browser transcripts, session
//! outcomes, connections, response heads) holds one, and no sealed row holds
//! one in plaintext. Plus: another user's connection is `NotFound` and
//! reaches no vendor; the caller's Macro token never reaches a vendor;
//! an absolute URL is a base-URL override, sent only to a host in the
//! provider's `allowed_hosts` (a provider with none refuses every one, its
//! own base URL's host included); dot segments, other schemes,
//! userinfo, ports and IP literals are refused before anything is sent; a
//! `Host` header doesn't move a call; hop-by-hop headers, and the headers
//! `Connection` names, are stripped; a bad placeholder value in a stored
//! config is refused at every call; and Macro's callback carries only the
//! session ID.
//!
//! The callback itself: a forged `state`, an MCP callback whose `iss` isn't
//! the recorded issuer, and an `installation_id` edited into an app
//! install's callback are refused before any code is exchanged or token
//! minted, and store nothing.

use crate::World;
use crate::modes::{self, Mode};
use crate::vendor::{Consent, Seen};
use crate::world::Implementation;
use crate::world::call::{api_def, api_request, fixed_api_host, identify_request};
use crate::world::caps::caps;
use crate::world::flow::{CONFIRM_PARAM, assert_lands_with_only_the_session, is_refused, query};
use crate::world::{PROD_ORIGIN, WEB_CALLBACK, journey, parse};
use bytes::Bytes;
use connector_core::model::{
    Account, AccountId, ConnectTarget, Connection, ConnectionConfig, ConnectionId, Credential,
    Error, Event, MacroUserId, Screen, Secret, SessionId, SessionOutcome, Status, StoredConnection,
};
use connector_core::ports::inbound::{Connections, Housekeeping};
use connector_core::ports::outbound::{ConnectionRepo, Vault};

const SEED: u64 = 0x5ec;

/// Hop-by-hop headers (RFC 9110 §7.6.1, plus the legacy proxy ones): about
/// one connection, never forwarded.
const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

async fn world(imp: &dyn Implementation, modes: Vec<Mode>) -> World {
    World::new(imp, SEED, PROD_ORIGIN, modes).await
}

/// One connected `oauth_code` connection (a fixed API host) for `ada`.
async fn connected(imp: &dyn Implementation) -> (World, Mode, connector_core::model::Connection) {
    let world = world(imp, vec![modes::oauth_code(), modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_code").clone();
    let conn = world.connect_ok(&World::user("ada"), &mode, "alice").await;
    (world, mode, conn)
}

fn get(uri: &str) -> http::Request<Bytes> {
    http::Request::get(uri)
        .body(Bytes::new())
        .unwrap_or_else(|e| panic!("{uri}: {e}"))
}

fn approve(account: &str) -> Consent {
    Consent::approve(account)
}

/// Whether `seen` is a code exchange (`grant_type=authorization_code`).
fn is_code_exchange(seen: &Seen) -> bool {
    url::form_urlencoded::parse(&seen.body)
        .any(|(k, v)| k == "grant_type" && v == "authorization_code")
}

/// Panics if a code exchange reached any vendor since `sent` requests.
fn assert_no_code_exchange_since(world: &World, sent: usize, what: &str) {
    let exchanges: Vec<String> = world.vendor.requests()[sent..]
        .iter()
        .filter(|s| is_code_exchange(s))
        .map(|s| s.url.to_string())
        .collect();
    assert!(
        exchanges.is_empty(),
        "{what}: a code was exchanged at {exchanges:?}"
    );
}

fn connected_events(world: &World) -> usize {
    world
        .events
        .events()
        .iter()
        .filter(|e| matches!(e, Event::Connected(_)))
        .count()
}

/// Whether a callback was turned away: refused outright, or the flow ended
/// (back to Macro's callback, the session `Failed`).
fn is_turned_away(res: &connector_core::model::Result<Screen>) -> bool {
    is_refused(res) || matches!(res, Ok(Screen::Done { .. }))
}

/// `state` with its last character changed, its prefix (the session) kept.
fn with_last_char_changed(state: &str) -> String {
    let mut chars: Vec<char> = state.chars().collect();
    let last = chars.last_mut().expect("a non-empty state");
    *last = if *last == 'A' { 'B' } else { 'A' };
    chars.into_iter().collect()
}

/// Text of every request a vendor saw, for scans.
fn seen_text(seen: &[Seen]) -> String {
    seen.iter()
        .map(|s| {
            format!(
                "{} {} {:?} {}",
                s.method,
                s.url,
                s.headers,
                String::from_utf8_lossy(&s.body)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// No canary leaves the core in any mode.
pub async fn no_canary_leaves_the_core_in_any_mode(imp: &dyn Implementation) {
    let world = world(imp, modes::all()).await;
    let mut users = Vec::new();
    for mode in world.modes.clone() {
        let user = World::user(&format!("ada.{}", mode.name));
        journey::full_as(&world, &user, &mode, caps(mode.name))
            .await
            .unwrap_or_else(|e| panic!("mode {}: {e}", mode.name));
        // Declined flows leave nothing behind either.
        if caps(mode.name).consent_page {
            let (_, screen) = world.decline_by_hand(&user, &mode).await;
            assert!(
                matches!(screen, Ok(Screen::Done { .. })),
                "mode {}: a decline ends the flow: {screen:?}",
                mode.name
            );
        }
        users.push(user);
    }
    let providers = connector_core::ports::inbound::Connect::providers(&world.service).await;
    world.note("providers", &providers);
    for user in &users {
        let listed = world.service.list(user).await;
        world.note("list", &listed);
    }
    world.assert_no_canary_leaked();
    world.assert_sealed_rows_hold_no_plaintext();
}

/// Sealed rows hold no plaintext secret.
pub async fn sealed_rows_hold_no_plaintext_secret(imp: &dyn Implementation) {
    let world = world(imp, modes::all()).await;
    let ada = World::user("ada");
    for mode in world.modes.clone() {
        world.connect_ok(&ada, &mode, "alice").await;
    }
    assert_eq!(world.connections.rows().len(), world.modes.len());
    world.assert_sealed_rows_hold_no_plaintext();
}

/// A successful flow, in every mode, lands on Macro's callback with only
/// the session ID and a one-time confirm code; no canary rides along.
pub async fn macros_callback_carries_only_the_session_id_and_a_confirm_code(
    imp: &dyn Implementation,
) {
    let world = world(imp, modes::all()).await;
    let ada = World::user("ada");
    for mode in world.modes.clone() {
        let run = world
            .connect(
                &ada,
                &mode,
                &Consent::Approve {
                    account: "alice".into(),
                },
            )
            .await;
        let landing = run
            .landing
            .as_ref()
            .unwrap_or_else(|e| panic!("mode {}: {e:?}", mode.name));
        assert_lands_with_only_the_session(landing, &parse(WEB_CALLBACK), &run.session.id);
        let code = query(landing)
            .remove(CONFIRM_PARAM)
            .unwrap_or_else(|| panic!("mode {}: no confirm code in {landing}", mode.name));
        world.canaries.assert_absent(
            &format!("mode {}: Macro's callback", mode.name),
            &landing.as_str().replace(&code, "<confirm>"),
        );
        assert!(
            matches!(run.confirmed, Some(Ok(_))),
            "mode {}: {:?}",
            mode.name,
            run.confirmed
        );
        assert!(
            matches!(run.outcome, Ok(SessionOutcome::Connected(_))),
            "mode {}: {:?}",
            mode.name,
            run.outcome
        );
    }
}

/// Another users connection is not found and reaches no vendor.
pub async fn another_users_connection_is_not_found_and_reaches_no_vendor(imp: &dyn Implementation) {
    let (world, mode, conn) = connected(imp).await;
    let ben = World::user("ben");
    let sent = world.vendor.requests().len();

    assert_eq!(
        world.service.get(&ben, &conn.id).await,
        Err(Error::NotFound)
    );
    let res = world.call(&ben, &conn.id, api_request(&mode)).await;
    assert!(matches!(res, Err(Error::NotFound)), "call: {res:?}");
    assert_eq!(
        world.service.disconnect(&ben, &conn.id).await,
        Err(Error::NotFound)
    );
    assert_eq!(world.service.list(&ben).await, Ok(vec![]));

    assert_eq!(
        world.vendor.requests().len(),
        sent,
        "nothing reached a vendor"
    );
    assert_eq!(world.vendor.stats(&mode.profile.name).revocations, 0);
    assert!(
        world.is_stored(&conn.id),
        "ben's disconnect didn't delete ada's row"
    );
    let ada = World::user("ada");
    assert_eq!(world.service.get(&ada, &conn.id).await, Ok(conn));
}

/// The callers macro token never reaches a vendor.
pub async fn the_callers_macro_token_never_reaches_a_vendor(imp: &dyn Implementation) {
    let (world, mode, conn) = connected(imp).await;
    let ada = World::user("ada");
    let token = world.tokens.issue(&ada);
    world.canaries.register(&token);
    let sent = world.vendor.requests().len();

    let mut req = api_request(&mode);
    req.headers_mut().insert(
        http::header::AUTHORIZATION,
        format!("Bearer {token}").parse().expect("header"),
    );
    let reply = world.call(&ada, &conn.id, req).await.expect("call");
    assert_eq!(reply.status, 200);

    let seen = world.vendor.requests();
    assert_eq!(seen.len(), sent + 1);
    let auth = seen[sent]
        .headers
        .get_all(http::header::AUTHORIZATION)
        .iter()
        .count();
    assert!(
        auth <= 1,
        "one Authorization header at most, the provider's"
    );
    world
        .canaries
        .assert_absent("requests vendors saw", &seen_text(&seen[sent..]));
    world.assert_no_canary_leaked();
}

/// One connected `oauth_pkce_rotating` connection (base URL
/// `www.googleapis.com`, allowed host `gmail.googleapis.com`) for `ada`.
async fn connected_with_allowed_hosts(
    imp: &dyn Implementation,
) -> (World, Mode, connector_core::model::Connection) {
    let world = world(imp, vec![modes::oauth_code(), modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let conn = world.connect_ok(&World::user("ada"), &mode, "alice").await;
    (world, mode, conn)
}

/// An absolute url to a host outside allowed hosts is invalid with nothing sent.
pub async fn an_absolute_url_to_a_host_outside_allowed_hosts_is_invalid_with_nothing_sent(
    imp: &dyn Implementation,
) {
    let (world, mode, conn) = connected_with_allowed_hosts(imp).await;
    let ada = World::user("ada");
    let api = api_def(&mode);
    let base_host = fixed_api_host(&mode).expect("a fixed base URL host");
    assert!(
        !api.allowed_hosts.contains(&base_host),
        "the base URL's host isn't listed in allowed_hosts"
    );
    let allowed = api.allowed_hosts.first().expect("an allowed host").clone();
    let (_, path) = identify_request(&mode);
    let sent = world.vendor.requests().len();
    for uri in [
        format!("https://evil.example{path}"),
        format!("https://{allowed}.evil.example{path}"),
        format!("https://evil.example/{allowed}{path}"),
        format!("https://sub.{allowed}{path}"),
        // Another provider's host is still off this provider's hosts.
        "https://api.notion.com/v1/users/me".to_owned(),
    ] {
        let res = world.call(&ada, &conn.id, get(&uri)).await;
        assert!(matches!(res, Err(Error::Invalid(_))), "{uri}: {res:?}");
    }
    assert_eq!(world.vendor.requests().len(), sent, "nothing was sent");
    assert!(world.vendor.strays().is_empty());
}

/// A provider without allowed hosts refuses every absolute URL off its base
/// host, lookalikes included; one on its base host (as Macro's importers
/// write them) goes exactly where the same request as a path goes.
pub async fn a_provider_without_allowed_hosts_refuses_every_absolute_url_off_its_base_host(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::oauth_code(), modes::nested_token()]).await;
    let ada = World::user("ada");
    for name in ["oauth_code", "nested_token"] {
        let mode = world.mode(name).clone();
        assert!(api_def(&mode).allowed_hosts.is_empty(), "{name}");
        let conn = world.connect_ok(&ada, &mode, "alice").await;
        let host = fixed_api_host(&mode).expect("a fixed base URL host");
        let base = api_def(&mode).base_url.trim_end_matches('/').to_owned();
        let (_, path) = identify_request(&mode);
        let userinfo = format!("https://{}@{host}{path}", "user");
        let sent = world.vendor.requests().len();
        for uri in [
            format!("http://{host}{path}"),
            format!("https://{host}:8443{path}"),
            format!("https://{host}:443{path}"),
            userinfo,
            format!("https://{host}.{path}"),
            format!("https://{host}.evil.example{path}"),
            format!("https://sub.{host}{path}"),
            format!("https://xn--{host}{path}"),
            format!("https://{host}{path}/../.."),
            "https://evil.example/".to_owned(),
        ] {
            let res = world.call(&ada, &conn.id, get(&uri)).await;
            assert!(
                matches!(res, Err(Error::Invalid(_))),
                "{name}: {uri}: {res:?}"
            );
        }
        assert_eq!(
            world.vendor.requests().len(),
            sent,
            "{name}: nothing was sent"
        );
        // The request as a path, then written out on the base URL and on its
        // host: the same URL each time.
        let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
        assert_eq!(reply.status, 200, "{name}");
        let as_path = world.vendor.requests()[sent].url.clone();
        for uri in [format!("{base}{path}"), format!("https://{host}{path}")] {
            let before = world.vendor.requests().len();
            let reply = world.call(&ada, &conn.id, get(&uri)).await.expect("call");
            assert_eq!(reply.status, 200, "{name}: {uri}");
            let seen = &world.vendor.requests()[before..];
            assert_eq!(seen.len(), 1, "{name}: {uri}");
            assert_eq!(seen[0].url, as_path, "{name}: {uri}");
        }
    }
    assert!(world.vendor.strays().is_empty());
}

/// An absolute url on an allowed host goes there.
pub async fn an_absolute_url_on_an_allowed_host_goes_there(imp: &dyn Implementation) {
    let (world, mode, conn) = connected_with_allowed_hosts(imp).await;
    let ada = World::user("ada");
    for host in &api_def(&mode).allowed_hosts {
        // A base-URL override names the whole path; nothing is prefixed.
        let uri = format!("https://{host}/gmail/v1/users/me/messages?q=x");
        let sent = world.vendor.requests().len();
        let res = world.call(&ada, &conn.id, get(&uri)).await;
        assert!(res.is_ok(), "{uri}: {res:?}");
        let seen = &world.vendor.requests()[sent..];
        assert_eq!(seen.len(), 1, "{uri}");
        assert_eq!(seen[0].url.as_str(), uri, "{uri}");
    }
    assert!(world.vendor.strays().is_empty());
}

/// Dot segments are refused raw or encoded.
pub async fn dot_segments_are_refused_raw_or_encoded(imp: &dyn Implementation) {
    let (world, _mode, conn) = connected(imp).await;
    let ada = World::user("ada");
    let sent = world.vendor.requests().len();
    for path in [
        "/v1/../admin",
        "/v1/./users/me",
        "/..",
        "/v1/%2e%2e/admin",
        "/v1/%2E%2E/admin",
        "/%2E%2E/",
        "/v1/.%2e/admin",
        "/v1/%2e/users",
        "/v1/..\\admin",
        "/v1/users/me/..",
    ] {
        let Ok(req) = http::Request::get(path).body(Bytes::new()) else {
            continue; // the http crate already refuses it
        };
        let res = world.call(&ada, &conn.id, req).await;
        assert!(matches!(res, Err(Error::Invalid(_))), "{path}: {res:?}");
    }
    assert_eq!(world.vendor.requests().len(), sent, "nothing was sent");
}

/// Other schemes userinfo ports and ip literals are refused.
pub async fn other_schemes_userinfo_ports_and_ip_literals_are_refused(imp: &dyn Implementation) {
    // On an allowed host, so only the scheme, userinfo, port or IP makes
    // each one wrong.
    let (world, mode, conn) = connected_with_allowed_hosts(imp).await;
    let ada = World::user("ada");
    let host = api_def(&mode)
        .allowed_hosts
        .first()
        .expect("an allowed host")
        .clone();
    let (_, path) = identify_request(&mode);
    let sent = world.vendor.requests().len();
    for uri in [
        format!("http://{host}{path}"),
        format!("ws://{host}{path}"),
        format!("ftp://{host}{path}"),
        format!("https://user@{host}{path}"),
        format!("https://user:pw@{host}{path}"),
        format!("https://{host}:8443{path}"),
        format!("https://127.0.0.1{path}"),
        format!("https://169.254.169.254{path}"),
        format!("https://10.0.0.1{path}"),
        format!("https://[::1]{path}"),
        format!("https://[fd00::1]{path}"),
        format!("https://2130706433{path}"),
    ] {
        let Ok(req) = http::Request::get(uri.as_str()).body(Bytes::new()) else {
            continue; // the http crate already refuses it
        };
        let res = world.call(&ada, &conn.id, req).await;
        assert!(matches!(res, Err(Error::Invalid(_))), "{uri}: {res:?}");
    }
    assert_eq!(world.vendor.requests().len(), sent, "nothing was sent");
    assert!(world.vendor.strays().is_empty());
}

/// A host header does not change the destination.
pub async fn a_host_header_does_not_change_the_destination(imp: &dyn Implementation) {
    let (world, mode, conn) = connected(imp).await;
    let ada = World::user("ada");
    let host = fixed_api_host(&mode).expect("fixed host");
    let sent = world.vendor.requests().len();
    let mut req = api_request(&mode);
    req.headers_mut()
        .insert(http::header::HOST, "evil.example".parse().expect("header"));
    let res = world.call(&ada, &conn.id, req).await;
    assert!(res.is_ok(), "{res:?}");
    let seen = &world.vendor.requests()[sent..];
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].url.host_str(), Some(host.as_str()));
    assert!(
        seen[0]
            .headers
            .get_all(http::header::HOST)
            .iter()
            .all(|v| v.as_bytes() != b"evil.example"),
        "the caller's Host header isn't forwarded"
    );
    assert!(world.vendor.strays().is_empty());
}

/// Hop by hop headers are stripped and others pass through.
pub async fn hop_by_hop_headers_are_stripped_and_others_pass_through(imp: &dyn Implementation) {
    let (world, mode, conn) = connected(imp).await;
    let ada = World::user("ada");
    let sent = world.vendor.requests().len();
    let mut req = api_request(&mode);
    for name in HOP_BY_HOP {
        req.headers_mut()
            .insert(name, "x-hop-test".parse().expect("header"));
    }
    req.headers_mut()
        .insert("x-request-note", "kept".parse().expect("header"));
    let res = world.call(&ada, &conn.id, req).await;
    assert!(res.is_ok(), "{res:?}");
    let seen = &world.vendor.requests()[sent..];
    assert_eq!(seen.len(), 1);
    for name in HOP_BY_HOP {
        assert!(
            !seen[0].headers.contains_key(name),
            "{name} reached the vendor"
        );
    }
    assert_eq!(
        seen[0].headers.get("x-request-note").map(|v| v.as_bytes()),
        Some(&b"kept"[..]),
        "end-to-end headers pass through"
    );
}

/// A pasted mcp url that isnt a public https server is refused at begin.
pub async fn a_pasted_mcp_url_that_isnt_a_public_https_server_is_refused_at_begin(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::mcp_dcr()]).await;
    let ada = World::user("ada");
    for bad in [
        "http://mcp.example.com/mcp",
        "https://user:pw@mcp.example.com/mcp",
        "https://mcp.example.com/mcp?x=1",
        "https://mcp.example.com/mcp#frag",
        "https://127.0.0.1/mcp",
        "https://[::1]/mcp",
        "https://169.254.169.254/latest",
        "https://localhost/mcp",
        "https://mcp.internal/mcp",
        "https://printer.local/mcp",
    ] {
        let res = world
            .begin_with(&ada, ConnectTarget::McpServer(parse(bad)), world.options())
            .await;
        assert!(matches!(res, Err(Error::Invalid(_))), "{bad}: {res:?}");
    }
    assert!(world.vendor.requests().is_empty(), "nothing was probed");
    assert!(world.sessions.sessions().is_empty());
}

/// A callback with a forged state is refused before any exchange.
pub async fn a_callback_with_a_forged_state_is_refused_before_any_exchange(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::oauth_code(), modes::oauth_pkce_rotating()]).await;
    let mode = world.mode("oauth_code").clone();
    let name = mode.profile.name.clone();
    let (ada, ben) = (World::user("ada"), World::user("ben"));

    // The last character changed: the prefix still names ada's session, but
    // the whole value must match before anything else is read.
    let at = world.to_vendor(&ada, &mode, "alice").await;
    let back = world
        .consent_at_vendor(&at, &approve("alice"))
        .expect("consent");
    let state = back.get("state").expect("the vendor echoes state").clone();
    let mut forged = back.clone();
    forged.insert("state".into(), with_last_char_changed(&state));
    let sent = world.vendor.requests().len();
    let res = world.arrive(forged).await;
    assert!(is_refused(&res), "a forged state: {res:?}");
    assert_no_code_exchange_since(&world, sent, "a forged state");
    assert_eq!(world.vendor.stats(&name).code_exchanges, 0);
    assert!(world.connections.rows().is_empty(), "nothing was stored");
    let outcome = world.outcome(&ada, &at.session.id).await;
    assert!(
        matches!(outcome, Ok(SessionOutcome::Pending)),
        "a forged callback doesn't end ada's flow: {outcome:?}"
    );

    // The forged callback spent nothing: the real one still connects.
    let res = world.arrive(back).await;
    assert!(
        matches!(res, Ok(Screen::Done { .. })),
        "the real callback: {res:?}"
    );
    assert!(matches!(
        world.outcome(&ada, &at.session.id).await,
        Ok(SessionOutcome::Connected(_))
    ));
    assert_eq!(world.vendor.stats(&name).code_exchanges, 1);

    // Ben's pending session's state with ada's code. The state finds ben's
    // flow; what ties a code to the flow that asked for it is PKCE: the
    // exchange carries ben's verifier, the vendor refuses ada's code, and
    // nothing is stored for anyone.
    let pkce = world.mode("oauth_pkce_rotating").clone();
    let ada_at = world.to_vendor(&ada, &pkce, "alice").await;
    let ada_back = world
        .consent_at_vendor(&ada_at, &approve("alice"))
        .expect("consent");
    let ben_at = world.to_vendor(&ben, &pkce, "bob").await;
    let ben_state = query(&ben_at.url)
        .get("state")
        .cloned()
        .expect("state on ben's authorize URL");
    let mut swapped = ada_back.clone();
    swapped.insert("state".into(), ben_state);
    let res = world.arrive(swapped).await;
    assert!(is_turned_away(&res), "ada's code on ben's state: {res:?}");
    assert_eq!(
        world.vendor.stats(&pkce.profile.name).code_exchanges,
        0,
        "ada's code bought no token"
    );
    assert!(
        world
            .connections
            .rows()
            .iter()
            .all(|r| r.connection.provider.0 != pkce.profile.name),
        "nothing was stored for ada's code"
    );
    let outcome = world.outcome(&ben, &ben_at.session.id).await;
    assert!(
        !matches!(outcome, Ok(SessionOutcome::Connected(_))),
        "ben's flow didn't connect alice: {outcome:?}"
    );
    assert!(matches!(
        world.outcome(&ada, &ada_at.session.id).await,
        Ok(SessionOutcome::Pending)
    ));
    assert_eq!(connected_events(&world), 1, "only ada's real connect");
    world.assert_no_canary_leaked();
}

/// RFC 9207, as the MCP authorization spec requires: `iss` on the callback
/// must be the issuer recorded when the flow began, before the code is
/// sent anywhere. The fake authorization server advertises
/// `authorization_response_iss_parameter_supported`, so a callback without
/// `iss` is refused too.
pub async fn an_mcp_callback_with_another_issuer_is_refused_before_any_exchange(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::mcp_cimd()]).await;
    let mode = world.mode("mcp_cimd").clone();
    let ada = World::user("ada");
    for (case, iss) in [
        ("another issuer", Some("https://evil.example")),
        ("no issuer", None),
    ] {
        let at = world.to_vendor(&ada, &mode, "alice").await;
        let mut back = world
            .consent_at_vendor(&at, &approve("alice"))
            .expect("consent");
        assert!(
            back.contains_key("iss"),
            "the authorization server sends iss: {back:?}"
        );
        if let Some(iss) = iss {
            back.insert("iss".into(), iss.into());
        } else {
            back.remove("iss");
        }
        let sent = world.vendor.requests().len();
        let res = world.arrive(back).await;
        assert!(is_turned_away(&res), "{case}: {res:?}");
        assert_no_code_exchange_since(&world, sent, case);
        let outcome = world.outcome(&ada, &at.session.id).await;
        assert!(
            matches!(
                outcome,
                Ok(SessionOutcome::Pending | SessionOutcome::Failed { .. })
            ),
            "{case}: {outcome:?}"
        );
    }
    assert_eq!(world.vendor.stats(&mode.profile.name).code_exchanges, 0);
    assert!(world.connections.rows().is_empty(), "nothing was stored");
    assert_eq!(connected_events(&world), 0);
    world.assert_no_canary_leaked();
}

/// `installation_id` is in the user's own address bar, and the app's key
/// can mint a token for any installation of the app: the service asks the
/// vendor which installations the installing user can reach before it
/// mints anything.
pub async fn an_installation_id_edited_into_the_callback_is_refused(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::app_install()]).await;
    let mode = world.mode("app_install").clone();
    let (ada, ben) = (World::user("ada"), World::user("ben"));

    // Bob installs the app: his installation exists, so a token could be
    // minted for it.
    let ben_at = world.to_vendor(&ben, &mode, "bob").await;
    let bob_back = world
        .consent_at_vendor(&ben_at, &approve("bob"))
        .expect("bob installs");
    let bobs = bob_back
        .get("installation_id")
        .cloned()
        .expect("bob's installation ID");

    // Alice installs too, then edits bob's installation ID into her callback.
    let at = world.to_vendor(&ada, &mode, "alice").await;
    let mut back = world
        .consent_at_vendor(&at, &approve("alice"))
        .expect("alice installs");
    assert_ne!(back.get("installation_id"), Some(&bobs));
    back.insert("installation_id".into(), bobs.clone());
    let res = world.arrive(back).await;
    assert!(is_turned_away(&res), "{res:?}");
    let outcome = world.outcome(&ada, &at.session.id).await;
    assert!(
        matches!(
            outcome,
            Ok(SessionOutcome::Pending | SessionOutcome::Failed { .. })
        ),
        "{outcome:?}"
    );

    let bobs_tokens = format!("/app/installations/{bobs}/access_tokens");
    let minted: Vec<String> = world
        .vendor
        .requests()
        .iter()
        .filter(|s| s.url.path().ends_with(&bobs_tokens))
        .map(|s| s.url.to_string())
        .collect();
    assert!(
        minted.is_empty(),
        "a token was asked for bob's installation: {minted:?}"
    );
    assert!(world.connections.rows().is_empty(), "nothing was stored");
    assert_eq!(connected_events(&world), 0);
    world.assert_no_canary_leaked();
}

/// Headers the connection header names are stripped too.
pub async fn headers_the_connection_header_names_are_stripped_too(imp: &dyn Implementation) {
    let (world, mode, conn) = connected(imp).await;
    let ada = World::user("ada");
    let sent = world.vendor.requests().len();
    let mut req = api_request(&mode);
    let headers = req.headers_mut();
    headers.insert(
        http::header::CONNECTION,
        "x-drop-me, X-Drop-Too".parse().expect("header"),
    );
    headers.insert("x-drop-me", "1".parse().expect("header"));
    headers.insert("x-drop-too", "2".parse().expect("header"));
    headers.insert("x-request-note", "kept".parse().expect("header"));
    let res = world.call(&ada, &conn.id, req).await;
    assert!(res.is_ok(), "{res:?}");
    let seen = &world.vendor.requests()[sent..];
    assert_eq!(seen.len(), 1);
    for name in ["connection", "x-drop-me", "x-drop-too"] {
        assert!(
            !seen[0].headers.contains_key(name),
            "{name} reached the vendor (RFC 9110 §7.6.1)"
        );
    }
    assert_eq!(
        seen[0].headers.get("x-request-note").map(|v| v.as_bytes()),
        Some(&b"kept"[..]),
        "headers Connection doesn't name pass through"
    );
}

/// Placeholder values are checked at intake, after identify and on every
/// call: a row whose config holds a bad shop (put there by a bug, a
/// migration or a hand edit) never makes the service send its token
/// anywhere.
pub async fn a_bad_value_in_a_stored_config_is_refused_at_every_call(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::shop_scoped()]).await;
    let mode = world.mode("shop_scoped").clone();
    let provider = mode.def.as_ref().expect("definition").id.clone();
    let client = world.installed[&mode.profile.name]
        .clients
        .as_ref()
        .expect("an OAuth client")
        .current
        .id
        .clone();
    let ada = World::user("ada");
    let bad = [
        "evil.example/x",
        "a.evil.example",
        "x@evil.example",
        "shop:443",
        "-shop",
        "shop%2eevil",
        "",
    ];
    for (i, shop) in bad.iter().enumerate() {
        let id = ConnectionId(format!("conn_bad_shop_{i}"));
        let credential = Credential::Token {
            access: Secret(world.canaries.mint("stored_shop_token")),
            refresh: None,
            expires_at: None,
        };
        let sealed = world
            .vault
            .seal(&ada, &id, &credential)
            .await
            .expect("seal");
        world
            .connections
            .upsert(StoredConnection {
                connection: Connection {
                    id: id.clone(),
                    user: ada.clone(),
                    provider: provider.clone(),
                    account: Account {
                        id: AccountId(format!("shop-{i}")),
                        label: format!("Shop {i}"),
                    },
                    scopes: vec![],
                    status: Status::Active,
                },
                config: ConnectionConfig([("shop".to_owned(), (*shop).to_owned())].into()),
                sealed,
                client: Some(client.clone()),
                expires_at: None,
                issued_at: None,
                version: 1,
            })
            .await
            .expect("upsert");
        for attempt in ["first", "second"] {
            let sent = world.vendor.requests().len();
            let res = world.call(&ada, &id, api_request(&mode)).await;
            assert!(
                matches!(res, Err(Error::Invalid(_))),
                "shop {shop:?}, {attempt} call: {res:?}"
            );
            assert_eq!(
                world.vendor.requests().len(),
                sent,
                "shop {shop:?}, {attempt} call: nothing was sent"
            );
        }
    }
    assert!(world.vendor.strays().is_empty());
    world.assert_no_canary_leaked();
}

/// `user`'s `oauth_code` flow by hand, approved as vendor account
/// `account` and back to the callback, but not confirmed: the session and
/// the one-time code its `Done` redirect carries (registered as a canary).
async fn parked(world: &World, user: &MacroUserId, account: &str) -> (SessionId, String) {
    let mode = world.mode("oauth_code").clone();
    let at = world.to_vendor(user, &mode, account).await;
    let back = world
        .consent_at_vendor(&at, &approve(account))
        .expect("consent");
    match world.arrive_unconfirmed(back).await {
        Ok(Screen::Done { redirect }) => {
            let code = world
                .confirm_code(&redirect)
                .unwrap_or_else(|| panic!("a successful flow lands with a code: {redirect}"));
            (at.session.id, code)
        }
        other => panic!("expected the flow to end on Macro's callback, got {other:?}"),
    }
}

/// Panics unless nothing was stored or published and `user`'s session `id`
/// is still pending.
async fn assert_nothing_connected(world: &World, user: &MacroUserId, id: &SessionId, what: &str) {
    assert!(
        world.connections.rows().is_empty(),
        "{what}: a row was stored"
    );
    assert_eq!(
        connected_events(world),
        0,
        "{what}: Connected was published"
    );
    let outcome = world.outcome(user, id).await;
    assert!(
        matches!(outcome, Ok(SessionOutcome::Pending)),
        "{what}: the flow is still waiting for its user, got {outcome:?}"
    );
}

/// Ada begins a flow and sends ben the link; ben's browser completes it with
/// his own vendor account and lands on Macro's callback, signed in as ben.
/// The callback stored nothing, so no one is connected: ben's confirm is
/// `NotFound`, ada's session waits, and only ada, confirming with the code,
/// gets the connection (RFC 9700 §4.7).
pub async fn a_second_browser_completing_another_users_link_connects_no_one_until_its_user_confirms(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let (ada, ben) = (World::user("ada"), World::user("ben"));
    let session = world.begin(&ada, &mode).await.expect("begin");

    let mut bens_browser = world.browser();
    let landing = bens_browser
        .connect(&session, &mode.profile.name, &approve("bob"))
        .await;
    world.note("ben's browser landing", &landing);
    world.note_transcript(bens_browser.transcript());
    let landing = landing.unwrap_or_else(|e| panic!("ben's browser: {e:?}"));
    assert_lands_with_only_the_session(&landing, &parse(WEB_CALLBACK), &session.id);
    let code = world
        .confirm_code(&landing)
        .unwrap_or_else(|| panic!("a successful flow lands with a code: {landing}"));
    assert_nothing_connected(&world, &ada, &session.id, "after ben's callback").await;

    assert_eq!(
        world.confirm(&ben, &session.id, &code).await,
        Err(Error::NotFound),
        "ben's Macro tab can't confirm ada's flow"
    );
    let read = world.outcome(&ben, &session.id).await;
    assert!(
        matches!(read, Err(Error::NotFound)),
        "nor read it: {read:?}"
    );
    assert_eq!(world.service.list(&ben).await, Ok(vec![]));
    assert_nothing_connected(&world, &ada, &session.id, "after ben's confirm").await;

    let conn = world
        .confirm(&ada, &session.id, &code)
        .await
        .expect("ada confirms her own flow");
    let outcome = world.outcome(&ada, &session.id).await;
    assert!(
        matches!(&outcome, Ok(SessionOutcome::Connected(c)) if *c == conn),
        "{outcome:?}"
    );
    assert_eq!(world.events.events(), vec![Event::Connected(conn.clone())]);
    assert_eq!(world.service.list(&ada).await, Ok(vec![conn]));
    world.assert_no_canary_leaked();
}

/// A parked flow's code, confirmed by any user but the one who began it, is
/// `NotFound` and changes nothing; the right user still confirms it after.
pub async fn confirm_by_another_user_is_not_found(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let (ada, ben) = (World::user("ada"), World::user("ben"));
    let (id, code) = parked(&world, &ada, "alice").await;
    assert_eq!(world.confirm(&ben, &id, &code).await, Err(Error::NotFound));
    assert_nothing_connected(&world, &ada, &id, "after ben's confirm").await;
    assert!(world.confirm(&ada, &id, &code).await.is_ok());
    world.assert_no_canary_leaked();
}

/// A wrong code is `Invalid` and changes nothing, however often it is
/// tried before the session expires; the right code then confirms.
pub async fn a_wrong_confirm_code_is_invalid_and_the_right_one_still_confirms(
    imp: &dyn Implementation,
) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let ada = World::user("ada");
    let (id, code) = parked(&world, &ada, "alice").await;
    let wrong = [
        with_last_char_changed(&code),
        String::new(),
        "x".repeat(code.len()),
        id.0.clone(),
    ];
    for guess in &wrong {
        let res = world.confirm(&ada, &id, guess).await;
        assert!(
            matches!(res, Err(Error::Invalid(_))),
            "a wrong code: {res:?}"
        );
    }
    assert_nothing_connected(&world, &ada, &id, "after wrong codes").await;
    let conn = world
        .confirm(&ada, &id, &code)
        .await
        .expect("the right code");
    assert_eq!(world.events.events(), vec![Event::Connected(conn)]);
    world.assert_no_canary_leaked();
}

/// A code works once: confirmed again by its user it is `Invalid`, by
/// anyone else `NotFound`, and neither stores or publishes anything more.
pub async fn a_used_confirm_code_is_refused_the_second_time(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let (ada, ben) = (World::user("ada"), World::user("ben"));
    let (id, code) = parked(&world, &ada, "alice").await;
    let conn = world
        .confirm(&ada, &id, &code)
        .await
        .expect("first confirm");
    let rows = format!("{:?}", world.connections.rows());

    let again = world.confirm(&ada, &id, &code).await;
    assert!(
        matches!(again, Err(Error::Invalid(_))),
        "a reused code: {again:?}"
    );
    assert_eq!(world.confirm(&ben, &id, &code).await, Err(Error::NotFound));
    assert_eq!(
        format!("{:?}", world.connections.rows()),
        rows,
        "nothing more stored"
    );
    assert_eq!(world.events.events(), vec![Event::Connected(conn.clone())]);
    let outcome = world.outcome(&ada, &id).await;
    assert!(
        matches!(&outcome, Ok(SessionOutcome::Connected(c)) if *c == conn),
        "{outcome:?}"
    );
    world.assert_no_canary_leaked();
}

/// Two confirms with the right code at once: exactly one stores the
/// connection and publishes `Connected`; the other is `Invalid`.
pub async fn two_confirms_at_once_connect_once(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let ada = World::user("ada");
    let (id, code) = parked(&world, &ada, "alice").await;

    let (first, second) = futures::join!(
        world.confirm(&ada, &id, &code),
        world.confirm(&ada, &id, &code)
    );
    let results = [first, second];
    let connected: Vec<_> = results.iter().filter_map(|r| r.as_ref().ok()).collect();
    assert_eq!(connected.len(), 1, "exactly one confirm wins: {results:?}");
    assert!(
        results.iter().any(|r| matches!(r, Err(Error::Invalid(_)))),
        "the other is told the code is used: {results:?}"
    );
    let conn = connected[0].clone();
    assert_eq!(
        world.events.events(),
        vec![Event::Connected(conn.clone())],
        "Connected is published once"
    );
    assert_eq!(world.service.list(&ada).await, Ok(vec![conn.clone()]));
    let outcome = world.outcome(&ada, &id).await;
    assert!(
        matches!(&outcome, Ok(SessionOutcome::Connected(c)) if *c == conn),
        "{outcome:?}"
    );
    world.assert_no_canary_leaked();
}

/// A session whose callback hasn't come back has nothing to confirm:
/// `NotFound`, whatever the code; and so has an unknown session.
pub async fn confirm_before_the_callback_is_not_found(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let at = world.to_vendor(&ada, &mode, "alice").await;
    assert_eq!(
        world.confirm(&ada, &at.session.id, "a-guess").await,
        Err(Error::NotFound)
    );
    assert_eq!(
        world
            .confirm(&ada, &SessionId("sess_unknown".into()), "a-guess")
            .await,
        Err(Error::NotFound)
    );
    assert_nothing_connected(&world, &ada, &at.session.id, "before the callback").await;
}

/// A parked flow not confirmed before its session expires is never
/// stored: the sweep expires it, and its code is then `NotFound`.
pub async fn confirm_after_the_session_expires_is_not_found(imp: &dyn Implementation) {
    let world = world(imp, vec![modes::oauth_code()]).await;
    let ada = World::user("ada");
    let (id, code) = parked(&world, &ada, "alice").await;
    world.clock.advance(world.config.session_ttl_secs + 1);
    let swept = world.service.expire_sessions().await;
    assert_eq!(swept, Ok(1), "the parked session expires");
    assert_eq!(world.confirm(&ada, &id, &code).await, Err(Error::NotFound));
    assert!(world.connections.rows().is_empty());
    assert_eq!(connected_events(&world), 0);
    let outcome = world.outcome(&ada, &id).await;
    assert!(
        matches!(outcome, Ok(SessionOutcome::Expired)),
        "{outcome:?}"
    );
    world.assert_no_canary_leaked();
}

/// In every mode, the confirm code goes to Macro's callback and nowhere
/// else: not to any vendor, not into the session store, a stored row,
/// an event, an audit entry, a log line or span, or any other screen or
/// answer (the codes are canaries from the moment they land).
pub async fn the_confirm_code_goes_nowhere_but_macros_landing(imp: &dyn Implementation) {
    let world = world(imp, modes::all()).await;
    let ada = World::user("ada");
    let mut codes = Vec::new();
    for mode in world.modes.clone() {
        let run = world.connect(&ada, &mode, &approve("alice")).await;
        run.connected();
        let landing = run
            .landing
            .as_ref()
            .unwrap_or_else(|e| panic!("mode {}: {e:?}", mode.name));
        let code = query(landing)
            .remove(CONFIRM_PARAM)
            .unwrap_or_else(|| panic!("mode {}: no code in {landing}", mode.name));
        codes.push((mode.name, code));
    }
    let vendors = seen_text(&world.vendor.requests());
    let sessions = format!("{:?}", world.sessions.sessions());
    for (mode, code) in &codes {
        assert!(
            !vendors.contains(code),
            "mode {mode}: a vendor saw the code"
        );
        assert!(
            !sessions.contains(code),
            "mode {mode}: the session store holds the code"
        );
    }
    world.assert_sealed_rows_hold_no_plaintext();
    world.assert_no_canary_leaked();
}

/// The spans a trace is read by: `connector.connect` (provider, session tag,
/// outcome), `connector.call` (connection, provider, host, status, outcome)
/// and `connector.refresh` (connection, provider, outcome), never the user
/// (a Macro user ID is an email) or the session ID.
pub async fn spans_name_the_connection_provider_and_outcome_never_the_user(
    imp: &dyn Implementation,
) {
    // A seed of its own, so the IDs below are this test's.
    let world = World::new(
        imp,
        SEED ^ 0x5fa2,
        PROD_ORIGIN,
        vec![modes::oauth_pkce_rotating()],
    )
    .await;
    let mode = world.mode("oauth_pkce_rotating").clone();
    let provider = conn_provider(&mode);
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    world.vendor.controls(&mode.profile.name).expire_tokens();
    let reply = world.call_api(&ada, &conn.id, &mode).await.expect("call");
    assert_eq!(reply.status, 200);

    let session = world
        .sessions
        .sessions()
        .into_iter()
        .map(|s| s.id)
        .next()
        .expect("the flow's session");
    let lines = world.canaries.logged();
    let connection = format!("connection={}", conn.id.0);
    let provider = format!("provider={provider}");
    let tag = format!(
        "session={}",
        connector_core::conventions::session_tag(&session)
    );

    let connect = span_text(&lines, "connector.connect", &tag);
    let call = span_text(&lines, "connector.call", &connection);
    let refresh = span_text(&lines, "connector.refresh", &connection);
    for (span, text, needles) in [
        (
            "connect",
            &connect,
            vec![provider.as_str(), "outcome=started"],
        ),
        (
            "call",
            &call,
            vec![provider.as_str(), "host=", "status=200", "outcome=answered"],
        ),
        (
            "refresh",
            &refresh,
            vec![provider.as_str(), "outcome=refreshed"],
        ),
    ] {
        for needle in needles {
            assert!(text.contains(needle), "{span} has no {needle}: {text}");
        }
    }
    for text in [&connect, &call, &refresh] {
        assert!(
            !text.contains("@example.com"),
            "the user is in a span: {text}"
        );
        assert!(
            !text.contains(&session.0),
            "the session ID is in a span: {text}"
        );
    }
    world.assert_no_canary_leaked();
}

/// Everything captured for the span `name` that has `needle` in one of its
/// lines: its opening and every record, matched by span ID (which the
/// subscriber reuses once a span closes, so only the lines between that
/// span's opening and the next opening of the same ID). Panics if no such
/// span was captured.
fn span_text(lines: &[String], name: &str, needle: &str) -> String {
    let id_of = |line: &str| -> Option<String> {
        let (_, rest) = line.split_once(&format!("{name} "))?;
        let rest = rest
            .strip_prefix("opened #")
            .or_else(|| rest.strip_prefix("recorded #"))?;
        rest.split_once(':').map(|(id, _)| id.to_owned())
    };
    let at = lines
        .iter()
        .position(|l| id_of(l).is_some() && l.contains(needle))
        .unwrap_or_else(|| panic!("no {name} span with {needle} was captured"));
    let Some(id) = id_of(&lines[at]) else {
        panic!("no span ID on {}", lines[at]);
    };
    let opened = format!("{name} opened #{id}:");
    let recorded = format!("{name} recorded #{id}:");
    let first = lines[..=at]
        .iter()
        .rposition(|l| l.contains(&opened))
        .unwrap_or(at);
    let last = lines[at + 1..]
        .iter()
        .position(|l| l.contains(&opened))
        .map_or(lines.len(), |i| at + 1 + i);
    lines[first..last]
        .iter()
        .filter(|l| l.contains(&opened) || l.contains(&recorded))
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

/// The provider a catalog mode connects.
fn conn_provider(mode: &Mode) -> String {
    match &mode.target {
        connector_core::model::ConnectTarget::Provider(id) => id.0.clone(),
        other => panic!("mode {} is not a catalog provider: {other:?}", mode.name),
    }
}
