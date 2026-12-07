use std::sync::atomic::Ordering;

use async_trait::async_trait;

use super::super::fakes::{CIMD, ISS, SERVER, World, env, u};
use super::*;
use crate::model::{ClientAuth, ClientId, Scope, Secret};

fn head(status: u16, headers: &[(&str, &str)]) -> http::response::Parts {
    let mut b = http::Response::builder().status(status);
    for (k, v) in headers {
        b = b.header(*k, *v);
    }
    b.body(()).unwrap().into_parts().0
}

#[test]
fn insufficient_scope_403_becomes_missing_scope() {
    let c = McpClassify;
    let h = head(
        403,
        &[(
            "www-authenticate",
            r#"Bearer error="insufficient_scope", scope="files:write files:admin", resource_metadata="https://mcp.example.com/.well-known/oauth-protected-resource", error_description="needs \"write\"""#,
        )],
    );
    assert_eq!(
        c.classify(&h, b""),
        Verdict::MissingScope(vec![
            Scope("files:write".into()),
            Scope("files:admin".into())
        ])
    );
    assert_eq!(
        c.classify(&head(403, &[]), b""),
        Verdict::Fine,
        "a plain 403 is the server's answer"
    );
    assert_eq!(
        c.classify(
            &head(
                403,
                &[(
                    "www-authenticate",
                    r#"Bearer error="invalid_token", scope="files:write""#
                )]
            ),
            b""
        ),
        Verdict::Fine,
        "a 403 challenge for another reason is the server's answer too"
    );
    assert_eq!(
        c.classify(
            &head(
                401,
                &[("www-authenticate", r#"Bearer error="invalid_token""#)]
            ),
            b""
        ),
        Verdict::Expired
    );
    assert_eq!(
        c.classify(&head(429, &[("retry-after", "7")]), b""),
        Verdict::RateLimited {
            retry_after_secs: 7
        }
    );
    assert_eq!(
        c.classify(&head(429, &[]), b""),
        Verdict::RateLimited {
            retry_after_secs: 60
        }
    );
    assert_eq!(c.classify(&head(500, &[]), b""), Verdict::Fine);
}

fn config(client: &str) -> ConnectionConfig {
    ConnectionConfig(
        [
            (SERVER_URL, SERVER),
            (RESOURCE, SERVER),
            (ISSUER, ISS),
            ("client_id", client),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect(),
    )
}

fn token(rt: Option<&str>) -> Credential {
    Credential::Token {
        access: Secret("old".into()),
        refresh: rt.map(|r| Secret(r.into())),
        expires_at: None,
    }
}

fn dcr(id: &str, auth: ClientAuth) -> OAuthClient {
    OAuthClient {
        id: ClientId(id.into()),
        secret: Some(Secret(format!("{id}-secret"))),
        auth,
    }
}

#[tokio::test]
async fn refresh_uses_the_cached_metadata_rotates_and_reports_revocation() {
    let (env, world) = (env(), World::new());
    env.registry
        .add(ISS, dcr("dcr-old", ClientAuth::Post), false);
    env.registry
        .add(ISS, dcr("dcr-new", ClientAuth::Basic), true);
    let spec = env.server_spec();
    let refresher = spec.refresher.as_ref().unwrap();

    let Refreshed::Fresh(Credential::Token {
        access,
        refresh,
        expires_at,
    }) = refresher
        .refresh(&token(Some("rt-1")), &config("dcr-old"), &world)
        .await
        .unwrap()
    else {
        panic!("a fresh token")
    };
    assert_eq!(
        (access.0.as_str(), refresh.unwrap().0.as_str(), expires_at),
        ("at-2", "rt-2", Some(4_600))
    );
    let f = world.last().form();
    assert_eq!(f["grant_type"], "refresh_token");
    assert_eq!(f["resource"], SERVER);
    assert_eq!(
        (f["client_id"].as_str(), f["client_secret"].as_str()),
        ("dcr-old", "dcr-old-secret"),
        "the client that issued the grant, not the current one"
    );

    assert!(matches!(
        refresher
            .refresh(&token(Some("rt-dead")), &config("dcr-old"), &world)
            .await
            .unwrap(),
        Refreshed::Revoked
    ));
    let fetches = |w: &World| {
        w.calls()
            .iter()
            .filter(|c| c.contains("oauth-authorization-server"))
            .count()
    };
    assert_eq!(fetches(&world), 1, "metadata cached for its max-age");

    env.clock.0.fetch_add(601, Ordering::SeqCst);
    refresher
        .refresh(&token(Some("rt-1")), &config("dcr-old"), &world)
        .await
        .unwrap();
    assert_eq!(fetches(&world), 2, "fetched again once expired");

    assert!(
        matches!(
            refresher
                .refresh(&token(None), &config("dcr-old"), &world)
                .await
                .unwrap(),
            Refreshed::Revoked
        ),
        "no refresh token: reconnect"
    );
    assert!(
        matches!(
            refresher
                .refresh(&token(Some("rt-1")), &config("dcr-gone"), &world)
                .await
                .unwrap(),
            Refreshed::Revoked
        ),
        "the issuing client is gone: reconnect"
    );
}

#[tokio::test]
async fn refresh_without_an_issuing_client_uses_the_current_one_and_cimd_is_public() {
    let (env, world) = (env(), World::new());
    env.registry
        .add(ISS, dcr("dcr-new", ClientAuth::Basic), true);
    let spec = env.server_spec();
    let refresher = spec.refresher.as_ref().unwrap();

    let mut no_client = config("x");
    no_client.0.remove("client_id");
    refresher
        .refresh(&token(Some("rt-1")), &no_client, &world)
        .await
        .unwrap();
    assert!(world.last().auth.unwrap().starts_with("Basic "));

    refresher
        .refresh(&token(Some("rt-1")), &config(CIMD), &world)
        .await
        .unwrap();
    let last = world.last();
    assert_eq!(last.auth, None);
    assert_eq!(last.form()["client_id"], CIMD);
}

#[tokio::test]
async fn a_refresh_token_that_does_not_rotate_is_kept() {
    let (env, mut world) = (env(), World::new());
    world.routes.insert(
        "POST https://auth.example.com/token".into(),
        (
            200,
            r#"{"access_token":"at-3","token_type":"Bearer"}"#.into(),
        ),
    );
    let spec = env.server_spec();
    let Refreshed::Fresh(Credential::Token {
        refresh,
        expires_at,
        ..
    }) = spec
        .refresher
        .as_ref()
        .unwrap()
        .refresh(&token(Some("rt-1")), &config(CIMD), &world)
        .await
        .unwrap()
    else {
        panic!("fresh")
    };
    assert_eq!(refresh.unwrap().0, "rt-1");
    assert_eq!(expires_at, None);
}

#[tokio::test]
async fn revoke_ends_the_refresh_token_else_the_access_token() {
    let (env, world) = (env(), World::new());
    let spec = env.server_spec();
    let revoker = spec.revoker.as_ref().unwrap();
    revoker
        .revoke(&token(Some("rt-2")), &config(CIMD), &world)
        .await
        .unwrap();
    let r = world.last();
    assert_eq!(r.url, "https://auth.example.com/revoke");
    assert_eq!(
        (
            r.form()["token"].as_str(),
            r.form()["token_type_hint"].as_str()
        ),
        ("rt-2", "refresh_token")
    );

    revoker
        .revoke(&token(None), &config(CIMD), &world)
        .await
        .unwrap();
    let r = world.last();
    assert_eq!(
        (
            r.form()["token"].as_str(),
            r.form()["token_type_hint"].as_str()
        ),
        ("old", "access_token")
    );
}

#[tokio::test]
async fn revoke_says_what_the_authorization_server_answered() {
    let spec = env().server_spec();
    let revoker = spec.revoker.as_ref().unwrap();
    let answer = |status: u16, body: &str| {
        let mut world = World::new();
        world.routes.insert(
            "POST https://auth.example.com/revoke".into(),
            (status, body.into()),
        );
        world
    };
    let world = answer(200, "");
    assert_eq!(
        revoker
            .revoke(&token(Some("rt-2")), &config(CIMD), &world)
            .await,
        Ok(Revocation::Revoked)
    );
    let world = answer(401, r#"{"error":"invalid_client","error_description":"x"}"#);
    let refused = revoker
        .revoke(&token(Some("rt-2")), &config(CIMD), &world)
        .await;
    assert!(
        matches!(&refused, Err(Error::Invalid(m)) if m.contains("401") && m.contains("invalid_client") && !m.contains('x')),
        "{refused:?}"
    );
    let world = answer(400, "not json");
    assert!(matches!(
        revoker
            .revoke(&token(Some("rt-2")), &config(CIMD), &world)
            .await,
        Err(Error::Invalid(_))
    ));
    for status in [429, 503] {
        let world = answer(status, "");
        assert_eq!(
            revoker
                .revoke(&token(Some("rt-2")), &config(CIMD), &world)
                .await,
            Err(Error::Unavailable)
        );
    }
}

struct Signed<'a>(&'a World, &'static str);

#[async_trait]
impl Upstream for Signed<'_> {
    async fn send(&self, mut req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        let url = McpEndpoints::new(Some(u(SERVER)))
            .resolve(&ConnectionConfig::default(), req.uri())
            .unwrap();
        *req.uri_mut() = url.as_str().parse().unwrap();
        req.headers_mut().insert(
            "authorization",
            format!("Bearer {}", self.1).parse().unwrap(),
        );
        self.0.send(req).await
    }
}

#[tokio::test]
async fn identify_proves_the_token_and_names_the_server() {
    let world = World::new();
    let spec = env().server_spec();
    let id = spec
        .identify
        .identify(&Signed(&world, "at-1"), &config(CIMD))
        .await
        .unwrap();
    assert_eq!(
        (id.account.id.0.as_str(), id.account.label.as_str()),
        (SERVER, "mcp.example.com")
    );
    let first = &world.seen()[0];
    assert_eq!(first.url, SERVER, "/ is the server URL");
    assert!(first.body.contains("\"initialize\""));

    let refused = spec
        .identify
        .identify(&Signed(&world, "bad"), &config(CIMD))
        .await;
    assert!(matches!(refused, Err(Error::Invalid(_))));
}

#[test]
fn calls_stay_on_the_servers_origin() {
    let e = McpEndpoints::new(Some(u(SERVER)));
    let cfg = ConnectionConfig::default();
    let resolve = |p: &str| e.resolve(&cfg, &p.parse::<http::Uri>().unwrap());
    assert_eq!(resolve("/").unwrap().as_str(), SERVER);
    assert_eq!(
        resolve("/?x=1").unwrap().as_str(),
        "https://mcp.example.com/mcp?x=1"
    );
    assert_eq!(
        resolve("/other").unwrap().as_str(),
        "https://mcp.example.com/other"
    );
    assert_eq!(
        resolve("https://mcp.example.com/mcp").unwrap().as_str(),
        SERVER
    );
    for away in [
        "https://evil.example/mcp",
        "http://mcp.example.com/mcp",
        "https://mcp.example.com:8443/mcp",
    ] {
        assert!(matches!(resolve(away), Err(Error::Invalid(_))), "{away}");
    }
    if let Ok(uri) = "//evil.example/x".parse::<http::Uri>() {
        let url = e.resolve(&cfg, &uri);
        assert!(
            url.as_ref()
                .map_or(true, |u| u.host_str() == Some("mcp.example.com")),
            "{url:?}"
        );
    }
}

#[test]
fn a_connection_with_its_server_in_config_resolves_there() {
    let e = McpEndpoints::new(None);
    let root: http::Uri = "/".parse().unwrap();
    assert_eq!(e.resolve(&config(CIMD), &root).unwrap().as_str(), SERVER);
    assert!(e.resolve(&ConnectionConfig::default(), &root).is_err());
}

#[test]
fn the_signer_puts_a_bearer_token_on() {
    let mut req = http::Request::new(Bytes::new());
    McpSigner
        .sign(&token(None), &ConnectionConfig::default(), &mut req)
        .unwrap();
    assert_eq!(req.headers()["authorization"], "Bearer old");
    assert!(req.headers()["authorization"].is_sensitive());
    assert!(
        McpSigner
            .sign(
                &Credential::Key(Secret("k".into())),
                &ConnectionConfig::default(),
                &mut req
            )
            .is_err()
    );
}

#[tokio::test]
async fn a_refused_client_is_unavailable_not_a_revoked_grant() {
    for error in [
        "invalid_client",
        "unauthorized_client",
        "temporarily_unavailable",
    ] {
        let (env, mut world) = (env(), World::new());
        world.routes.insert(
            "POST https://auth.example.com/token".into(),
            (401, format!(r#"{{"error":"{error}"}}"#)),
        );
        let spec = env.server_spec();
        let refreshed = spec
            .refresher
            .as_ref()
            .unwrap()
            .refresh(&token(Some("rt-1")), &config(CIMD), &world)
            .await;
        assert!(matches!(refreshed, Err(Error::Unavailable)), "{error}");
    }
}

#[test]
fn a_request_naming_only_another_authority_is_refused_not_sent_to_the_server() {
    let e = McpEndpoints::new(Some(u(SERVER)));
    let uri: http::Uri = "evil.example:443".parse().unwrap();
    assert!(uri.scheme().is_none() && uri.authority().is_some());
    assert!(matches!(
        e.resolve(&ConnectionConfig::default(), &uri),
        Err(Error::Invalid(_))
    ));
}
