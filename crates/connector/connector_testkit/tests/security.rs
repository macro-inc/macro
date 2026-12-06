//! Security invariants: no credential ever leaves the core, and no user
//! reaches another's connection.
//!
//! Every fake secret is a canary. After full journeys of every auth mode,
//! nothing that left the core (errors, events, audit entries, `Debug` of
//! every returned value, hosted-page screens, browser transcripts, session
//! outcomes, connections, response heads) holds one, and no sealed row holds
//! one in plaintext. Plus: another user's connection is `NotFound` and
//! reaches no vendor; the caller's Macro token never reaches a vendor;
//! absolute URLs off the allowed hosts, dot segments, other schemes,
//! userinfo, ports and IP literals are refused before anything is sent; a
//! `Host` header doesn't move a call; hop-by-hop headers are stripped; and
//! Macro's callback carries only the session ID.

use bytes::Bytes;
use connector_core::model::{ConnectTarget, Error, Screen, SessionOutcome};
use connector_core::ports::inbound::Connections;
use connector_testkit::World;
use connector_testkit::modes::{self, Mode};
use connector_testkit::vendor::{Consent, Seen};
use connector_testkit::world::call::{api_request, fixed_api_host, identify_request};
use connector_testkit::world::caps::caps;
use connector_testkit::world::flow::assert_lands_with_only_the_session;
use connector_testkit::world::{PROD_ORIGIN, WEB_CALLBACK, journey, parse};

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

fn world(modes: Vec<Mode>) -> World {
    World::new(SEED, PROD_ORIGIN, modes)
}

/// One connected `oauth_code` connection (a fixed API host) for `ada`.
async fn connected() -> (World, Mode, connector_core::model::Connection) {
    let world = world(vec![modes::oauth_code(), modes::oauth_pkce_rotating()]);
    let mode = world.mode("oauth_code").clone();
    let conn = world.connect_ok(&World::user("ada"), &mode, "alice").await;
    (world, mode, conn)
}

fn get(uri: &str) -> http::Request<Bytes> {
    http::Request::get(uri)
        .body(Bytes::new())
        .unwrap_or_else(|e| panic!("{uri}: {e}"))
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

#[tokio::test]
async fn no_canary_leaves_the_core_in_any_mode() {
    let world = world(modes::all());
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
    let providers =
        connector_core::ports::inbound::Connect::providers(world.service.as_ref()).await;
    world.note("providers", &providers);
    for user in &users {
        let listed = world.service.list(user).await;
        world.note("list", &listed);
    }
    world.assert_no_canary_leaked();
    world.assert_sealed_rows_hold_no_plaintext();
}

#[tokio::test]
async fn sealed_rows_hold_no_plaintext_secret() {
    let world = world(modes::all());
    let ada = World::user("ada");
    for mode in world.modes.clone() {
        world.connect_ok(&ada, &mode, "alice").await;
    }
    assert_eq!(world.connections.rows().len(), world.modes.len());
    world.assert_sealed_rows_hold_no_plaintext();
}

#[tokio::test]
async fn macros_callback_carries_only_the_session_id() {
    let world = world(modes::all());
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
        world.canaries.assert_absent(
            &format!("mode {}: Macro's callback", mode.name),
            landing.as_str(),
        );
        assert!(
            matches!(run.outcome, Ok(SessionOutcome::Connected(_))),
            "mode {}: {:?}",
            mode.name,
            run.outcome
        );
    }
}

#[tokio::test]
async fn another_users_connection_is_not_found_and_reaches_no_vendor() {
    let (world, mode, conn) = connected().await;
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

#[tokio::test]
async fn the_callers_macro_token_never_reaches_a_vendor() {
    let (world, mode, conn) = connected().await;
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
        .assert_absent("requests vendors saw", &seen_text(&seen));
    world.assert_no_canary_leaked();
}

#[tokio::test]
async fn absolute_urls_off_the_allowed_hosts_are_refused_before_anything_is_sent() {
    let (world, mode, conn) = connected().await;
    let ada = World::user("ada");
    let host = fixed_api_host(&mode).expect("oauth_code has a fixed host");
    let (_, path) = identify_request(&mode);
    let sent = world.vendor.requests().len();
    for uri in [
        format!("https://evil.example{path}"),
        format!("https://{host}.evil.example{path}"),
        format!("https://evil.example/{host}{path}"),
        format!("https://sub.{host}{path}"),
        // Another provider's host is still off this connection's hosts.
        "https://www.googleapis.com/oauth2/v3/userinfo".to_owned(),
    ] {
        let res = world.call(&ada, &conn.id, get(&uri)).await;
        assert!(matches!(res, Err(Error::Invalid(_))), "{uri}: {res:?}");
    }
    assert_eq!(world.vendor.requests().len(), sent, "nothing was sent");
    assert!(world.vendor.strays().is_empty());
}

#[tokio::test]
async fn an_absolute_url_on_an_allowed_host_goes_there() {
    let world = world(vec![modes::oauth_pkce_rotating()]);
    let mode = world.mode("oauth_pkce_rotating").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;
    let def = mode.def.as_ref().expect("definition");
    let (_, path) = identify_request(&mode);
    for host in &def.api.hosts {
        let uri = format!("https://{host}{}{path}", def.api.base_path);
        let sent = world.vendor.requests().len();
        let res = world.call(&ada, &conn.id, get(&uri)).await;
        assert!(res.is_ok(), "{uri}: {res:?}");
        let seen = &world.vendor.requests()[sent..];
        assert_eq!(seen.len(), 1, "{uri}");
        assert_eq!(seen[0].url.host_str(), Some(host.as_str()), "{uri}");
    }
    assert!(world.vendor.strays().is_empty());
}

#[tokio::test]
async fn dot_segments_are_refused_raw_or_encoded() {
    let (world, _mode, conn) = connected().await;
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

#[tokio::test]
async fn other_schemes_userinfo_ports_and_ip_literals_are_refused() {
    let (world, mode, conn) = connected().await;
    let ada = World::user("ada");
    let host = fixed_api_host(&mode).expect("fixed host");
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

#[tokio::test]
async fn a_host_header_does_not_change_the_destination() {
    let (world, mode, conn) = connected().await;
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

#[tokio::test]
async fn hop_by_hop_headers_are_stripped_and_others_pass_through() {
    let (world, mode, conn) = connected().await;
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

#[tokio::test]
async fn a_pasted_mcp_url_that_isnt_a_public_https_server_is_refused_at_begin() {
    let world = world(vec![modes::mcp_dcr()]);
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
