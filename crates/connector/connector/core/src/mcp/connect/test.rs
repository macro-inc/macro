use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::json;

use super::super::fakes::{CALLBACK, CIMD, ISS, SERVER, SESSION, World, env, invalid, query};
use super::super::oauth::s256;
use super::*;
use crate::model::Credential;
use crate::provider_def::ProviderDef;

#[tokio::test]
async fn discovery_registration_authorize_and_token_end_to_end() {
    let (env, world) = (env(), World::new());
    let (to, state) = env.start(&world, &[]).await.unwrap();

    assert_eq!(
        world.calls(),
        vec![
            "POST https://mcp.example.com/mcp",
            "GET https://mcp.example.com/.well-known/oauth-protected-resource/mcp",
            "GET https://auth.example.com/.well-known/oauth-authorization-server",
            "POST https://auth.example.com/register",
        ]
    );
    let reg: serde_json::Value = serde_json::from_str(&world.seen()[3].body).unwrap();
    assert_eq!(reg["redirect_uris"], json!([CALLBACK]));
    assert_eq!(reg["application_type"], "web");
    assert_eq!(
        reg["token_endpoint_auth_method"], "client_secret_basic",
        "RFC 8414 default"
    );
    assert_eq!(env.registry.puts.load(Ordering::SeqCst), 1);

    assert_eq!(
        to.as_str().split('?').next(),
        Some("https://auth.example.com/authorize")
    );
    let q = query(&to);
    assert_eq!(q["response_type"], "code");
    assert_eq!(q["client_id"], "dcr-1");
    assert_eq!(q["redirect_uri"], CALLBACK);
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(q["resource"], SERVER);
    assert_eq!(
        q["scope"], "files:read offline_access",
        "the 401's scope, not all of scopes_supported"
    );
    assert!(
        q["state"].starts_with(&format!("{SESSION}.")),
        "the state names the session"
    );
    let pending: Pending = serde_json::from_slice(&state.0).unwrap();
    assert_eq!(s256(&pending.verifier), q["code_challenge"]);
    assert!(
        !String::from_utf8(state.0.clone())
            .unwrap()
            .contains("s3cret"),
        "no secret in the session"
    );

    let grant = env
        .callback(
            &world,
            state,
            &[("code", "code-1"), ("state", &q["state"]), ("iss", ISS)],
        )
        .await
        .unwrap();
    let token = world.last();
    assert_eq!(token.url, "https://auth.example.com/token");
    let f = token.form();
    assert_eq!(f["grant_type"], "authorization_code");
    assert_eq!(f["code_verifier"], pending.verifier);
    assert_eq!(f["resource"], SERVER);
    assert_eq!(f["redirect_uri"], CALLBACK);
    assert!(!f.contains_key("client_secret"));
    assert_eq!(
        token.auth.as_deref(),
        Some(format!("Basic {}", STANDARD.encode("dcr-1:s3cret")).as_str())
    );
    let Credential::Token {
        access,
        refresh,
        expires_at,
    } = grant.credential
    else {
        panic!("a token")
    };
    assert_eq!(
        (access.0.as_str(), refresh.unwrap().0.as_str(), expires_at),
        ("at-1", "rt-1", Some(4_600))
    );
    let want: BTreeMap<String, String> = [
        (SERVER_URL, SERVER),
        (RESOURCE, SERVER),
        (ISSUER, ISS),
        (CLIENT_ID, "dcr-1"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect();
    assert_eq!(grant.config.0, want);
    assert_eq!(grant.client, Some(ClientId("dcr-1".into())));
    assert_eq!(
        grant.scopes,
        vec![Scope("files:read".into()), Scope("offline_access".into())],
        "no scope in the token response: what was asked"
    );

    // A second user: the registration and the AS metadata are reused.
    let before = world.seen().len();
    env.start(&world, &[]).await.unwrap();
    assert_eq!(
        world.calls()[before..].to_vec(),
        vec!["POST https://mcp.example.com/mcp".to_string()],
        "only the probe, for its scope challenge"
    );
    assert_eq!(world.registrations.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_client_id_metadata_document_is_preferred_and_needs_no_registration() {
    let (env, mut world) = (env(), World::new());
    world.asm["client_id_metadata_document_supported"] = json!(true);
    let (to, state) = env.start(&world, &[]).await.unwrap();
    let q = query(&to);
    assert_eq!(q["client_id"], CIMD);
    assert!(!world.calls().iter().any(|c| c.contains("/register")));
    assert_eq!(env.registry.puts.load(Ordering::SeqCst), 0);

    let grant = env
        .callback(
            &world,
            state,
            &[("code", "code-1"), ("state", &q["state"]), ("iss", ISS)],
        )
        .await
        .unwrap();
    let token = world.last();
    assert_eq!(token.auth, None, "a public client sends no secret");
    assert_eq!(token.form()["client_id"], CIMD);
    assert_eq!(grant.client, Some(ClientId(CIMD.into())));
    assert_eq!(grant.config.0[CLIENT_ID], CIMD);
}

#[tokio::test]
async fn metadata_naming_a_different_issuer_is_refused() {
    let (env, mut world) = (env(), World::new());
    world.asm["issuer"] = json!("https://evil.example.com");
    let msg = invalid(env.start(&world, &[]).await);
    assert!(msg.contains("different issuer"), "{msg}");
    assert!(
        !world
            .calls()
            .iter()
            .any(|c| c.contains("/register") || c.contains("/token"))
    );
}

#[tokio::test]
async fn a_server_with_neither_cimd_nor_dcr_is_refused_clearly() {
    let (env, mut world) = (env(), World::new());
    world
        .asm
        .as_object_mut()
        .unwrap()
        .remove("registration_endpoint");
    let msg = invalid(env.start(&world, &[]).await);
    assert!(
        msg.contains("neither Client ID Metadata Documents nor dynamic client registration"),
        "{msg}"
    );
    assert!(msg.contains(ISS), "{msg}");
}

#[tokio::test]
async fn an_authorization_server_without_s256_is_refused() {
    let (env, mut world) = (env(), World::new());
    world.asm["code_challenge_methods_supported"] = json!(["plain"]);
    assert!(invalid(env.start(&world, &[]).await).contains("S256"));

    let (env, mut world) = (super::super::fakes::env(), World::new());
    world
        .asm
        .as_object_mut()
        .unwrap()
        .remove("code_challenge_methods_supported");
    assert!(
        invalid(env.start(&world, &[]).await).contains("S256"),
        "absent means no PKCE"
    );
}

#[tokio::test]
async fn well_known_fallbacks_and_openid_discovery() {
    let (env, mut world) = (env(), World::new());
    world.challenge = Some("Bearer".into());
    world.prm = json!({
        "resource": "https://mcp.example.com",
        "authorization_servers": ["https://auth.example.com/tenant1"],
        "scopes_supported": ["files:read"],
    });
    let mut asm = world.asm.clone();
    asm["issuer"] = json!("https://auth.example.com/tenant1");
    world.routes.insert(
        "GET https://mcp.example.com/.well-known/oauth-protected-resource".into(),
        (200, world.prm.to_string()),
    );
    world.routes.insert(
        "GET https://mcp.example.com/.well-known/oauth-protected-resource/mcp".into(),
        (404, String::new()),
    );
    world.routes.insert(
        "GET https://auth.example.com/.well-known/openid-configuration/tenant1".into(),
        (200, asm.to_string()),
    );
    let (to, _) = env
        .start(&world, &[Scope("files:write".into())])
        .await
        .unwrap();
    assert_eq!(
        world.calls()[..6],
        [
            "POST https://mcp.example.com/mcp",
            "GET https://mcp.example.com/.well-known/oauth-protected-resource/mcp",
            "GET https://mcp.example.com/.well-known/oauth-protected-resource",
            "GET https://auth.example.com/.well-known/oauth-authorization-server/tenant1",
            "GET https://auth.example.com/.well-known/openid-configuration/tenant1",
            "POST https://auth.example.com/register",
        ]
    );
    let q = query(&to);
    assert_eq!(
        q["resource"], "https://mcp.example.com",
        "the server's resource, exactly as written"
    );
    assert_eq!(
        q["scope"], "files:read offline_access files:write",
        "scopes_supported, plus what the caller asked for"
    );
}

#[tokio::test]
async fn the_server_cannot_point_its_metadata_or_resource_elsewhere() {
    let (env, mut world) = (env(), World::new());
    world.challenge = Some(r#"Bearer resource_metadata="https://other.example.net/prm""#.into());
    assert!(invalid(env.start(&world, &[]).await).contains("another host"));
    assert!(
        !world
            .calls()
            .iter()
            .any(|c| c.contains("other.example.net"))
    );

    for resource in [
        "https://api.victim.example/mcp",
        "https://mcp.example.com/other",
    ] {
        let (env, mut world) = (super::super::fakes::env(), World::new());
        world.prm["resource"] = json!(resource);
        assert!(
            invalid(env.start(&world, &[]).await).contains("different resource"),
            "{resource}"
        );
    }
}

#[tokio::test]
async fn probe_answers_other_than_a_challenge() {
    for (status, refused) in [(200, "without sign-in"), (302, "redirects")] {
        let (env, mut world) = (env(), World::new());
        world.routes.insert(
            "POST https://mcp.example.com/mcp".into(),
            (status, "{}".into()),
        );
        assert!(
            invalid(env.start(&world, &[]).await).contains(refused),
            "{status}"
        );
        assert_eq!(world.calls().len(), 1, "{status}: nothing more fetched");
    }
    for status in [429, 503] {
        let (env, mut world) = (env(), World::new());
        world.routes.insert(
            "POST https://mcp.example.com/mcp".into(),
            (status, String::new()),
        );
        assert!(matches!(
            env.start(&world, &[]).await,
            Err(Error::Unavailable)
        ));
    }
    // A 404 falls through to the well-known URLs.
    let (env, mut world) = (env(), World::new());
    world.routes.insert(
        "POST https://mcp.example.com/mcp".into(),
        (404, String::new()),
    );
    let (to, _) = env.start(&world, &[]).await.unwrap();
    assert_eq!(
        query(&to)["scope"],
        "files:read files:write offline_access",
        "no challenge: scopes_supported"
    );
}

#[tokio::test]
async fn a_callback_from_the_wrong_issuer_or_session_is_refused_before_the_code_is_sent() {
    for params in [
        vec![("code", "code-1"), ("iss", "https://evil.example.com")],
        // iss is advertised, so it must be present.
        vec![("code", "code-1")],
        vec![("code", "code-1"), ("iss", ISS), ("state", "sess_1.forged")],
    ] {
        let (env, world) = (env(), World::new());
        let (to, state) = env.start(&world, &[]).await.unwrap();
        let q = query(&to);
        let mut p = params.clone();
        if !p.iter().any(|(k, _)| *k == "state") {
            p.push(("state", &q["state"]));
        }
        invalid(env.callback(&world, state, &p).await);
        assert!(
            !world.calls().iter().any(|c| c.ends_with("/token")),
            "code never redeemed: {params:?}"
        );
    }
}

#[tokio::test]
async fn a_declined_consent_or_refused_code_is_invalid() {
    let (env, world) = (env(), World::new());
    let (to, state) = env.start(&world, &[]).await.unwrap();
    let q = query(&to);
    let msg = invalid(
        env.callback(
            &world,
            state.clone(),
            &[
                ("error", "access_denied"),
                ("state", &q["state"]),
                ("iss", ISS),
            ],
        )
        .await,
    );
    assert!(msg.contains("declined"), "{msg}");
    let msg = invalid(
        env.callback(
            &world,
            state,
            &[("code", "bad"), ("state", &q["state"]), ("iss", ISS)],
        )
        .await,
    );
    assert!(msg.contains("invalid_grant"), "{msg}");
}

fn catalog_def(yaml: &str) -> ProviderDef {
    serde_yaml::from_str(yaml).unwrap()
}

#[tokio::test]
async fn a_catalog_definition_asks_its_scopes_and_params() {
    let (env, world) = (env(), World::new());
    let def = catalog_def(
        r#"
id: example-mcp
name: Example
connect:
  kind: mcp_oauth
  scopes: [files:admin]
  params: { prompt: login }
api:
  base_url: https://mcp.example.com
  mcp_endpoint: /mcp
  auth: { kind: bearer }
"#,
    );
    let spec = env.mcp.for_def(&def).unwrap();
    let (to, _) = env.start_with(&spec, &world, &[]).await.unwrap();
    let q = query(&to);
    assert_eq!(
        q["scope"], "files:admin",
        "the definition's scopes, not the challenge's"
    );
    assert_eq!(q["prompt"], "login");
    assert_eq!(q["resource"], SERVER);

    let (to, _) = env
        .start_with(&spec, &world, &[Scope("files:write".into())])
        .await
        .unwrap();
    assert_eq!(query(&to)["scope"], "files:admin files:write");
}

#[tokio::test]
async fn a_catalog_definition_sends_what_connect_sent() {
    // No scopes: offline_access alone, because the AS lists it; the
    // challenge's scope isn't used. resource is the server URL as `url`
    // writes it (a root URL keeps its slash), not the metadata's.
    let (env, mut world) = (env(), World::new());
    world.prm["resource"] = json!("https://mcp.example.com");
    let def = catalog_def(
        r#"
id: example-mcp
name: Example
connect: { kind: mcp_oauth }
api:
  base_url: https://mcp.example.com
  mcp_endpoint: /mcp
  auth: { kind: bearer }
"#,
    );
    let spec = env.mcp.for_def(&def).unwrap();
    let (to, state) = env.start_with(&spec, &world, &[]).await.unwrap();
    let q = query(&to);
    assert_eq!(q["scope"], "offline_access");
    assert_eq!(q["resource"], SERVER);
    let params = BTreeMap::from([
        ("code".to_owned(), "code-1".to_owned()),
        ("state".to_owned(), q["state"].clone()),
        ("iss".to_owned(), ISS.to_owned()),
    ]);
    let Advance::Done(grant) = env
        .advance(&spec, &world, &[], state, Input::Callback(params))
        .await
        .unwrap()
    else {
        panic!("expected Done")
    };
    assert_eq!(
        world.last().form()["resource"],
        SERVER,
        "the same resource on the token request"
    );
    assert_eq!(grant.config.0[RESOURCE], SERVER, "and on every refresh");

    // Without offline_access at the AS: no scope at all.
    let (env, mut world) = (super::super::fakes::env(), World::new());
    world.asm["scopes_supported"] = json!(["files:read"]);
    let spec = env.mcp.for_def(&def).unwrap();
    let (to, _) = env.start_with(&spec, &world, &[]).await.unwrap();
    assert!(!query(&to).contains_key("scope"), "{to}");

    // A base_url with a trailing slash names the same server.
    let root = catalog_def(
        r#"
id: slash-mcp
name: Slash
connect: { kind: mcp_oauth }
api:
  base_url: https://mcp.example.com/mcp/
  mcp_endpoint: /
  auth: { kind: bearer }
hooks: { connect: mcp_dcr }
"#,
    );
    let (env, mut world) = (super::super::fakes::env(), World::new());
    world.asm["client_id_metadata_document_supported"] = json!(true);
    let spec = env.mcp.for_def(&root).unwrap();
    let (to, _) = env.start_with(&spec, &world, &[]).await.unwrap();
    let q = query(&to);
    assert_eq!(q["resource"], SERVER, "{to}");
    assert_eq!(
        q["client_id"], "dcr-1",
        "mcp_dcr registers even where CIMD is offered"
    );
}

#[tokio::test]
async fn a_tenant_subdomain_is_asked_first_and_saved() {
    let (env, world) = (env(), World::new());
    let def = catalog_def(
        r#"
id: tenant-mcp
name: Tenant
connect: { kind: mcp_oauth }
api:
  base_url: https://{subdomain}.example.com
  mcp_endpoint: /mcp
  auth: { kind: bearer }
hooks: { connect: zendesk_subdomain }
"#,
    );
    let spec = env.mcp.for_def(&def).unwrap();
    let Advance::Show(Step::Form(fields), state) = env
        .advance(&spec, &world, &[], FlowState::default(), Input::Start)
        .await
        .unwrap()
    else {
        panic!("expected the subdomain form")
    };
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].name, "subdomain");
    assert!(world.calls().is_empty(), "nothing fetched before the form");

    for bad in ["-x", "a.b", "", "evil.com/x"] {
        let form = BTreeMap::from([("subdomain".to_owned(), Secret(bad.into()))]);
        let Advance::Show(Step::Form(again), _) = env
            .advance(&spec, &world, &[], state.clone(), Input::Form(form))
            .await
            .unwrap()
        else {
            panic!("{bad}: expected the form again")
        };
        assert!(
            again[0].note.as_deref().unwrap().contains("one part"),
            "{bad}"
        );
    }
    assert!(world.calls().is_empty());

    let form = BTreeMap::from([("subdomain".to_owned(), Secret("MCP".into()))]);
    let Advance::Show(Step::Redirect(to), state) = env
        .advance(&spec, &world, &[], state, Input::Form(form))
        .await
        .unwrap()
    else {
        panic!("expected the redirect")
    };
    assert_eq!(world.calls()[0], "POST https://mcp.example.com/mcp");
    let q = query(&to);
    let params = BTreeMap::from([
        ("code".to_owned(), "code-1".to_owned()),
        ("state".to_owned(), q["state"].clone()),
        ("iss".to_owned(), ISS.to_owned()),
    ]);
    let Advance::Done(grant) = env
        .advance(&spec, &world, &[], state, Input::Callback(params))
        .await
        .unwrap()
    else {
        panic!("expected Done")
    };
    assert_eq!(grant.config.0["subdomain"], "mcp");
    assert_eq!(grant.config.0[SERVER_URL], SERVER);
}

#[tokio::test]
async fn authorization_servers_on_private_hosts_are_refused_before_any_fetch() {
    for issuer in [
        "https://10.0.0.1",
        "https://[::1]",
        "https://auth",
        "https://auth.internal",
        "https://auth.local",
        "https://auth.localhost",
    ] {
        let (env, mut world) = (env(), World::new());
        world.prm["authorization_servers"] = json!([issuer]);
        let msg = invalid(env.start(&world, &[]).await);
        assert!(msg.contains("public host"), "{issuer}: {msg}");
        assert_eq!(
            world.calls().len(),
            2,
            "{issuer}: only the probe and the resource metadata"
        );
    }
}

#[test]
fn a_subdomain_is_one_dns_label_of_at_most_63_characters() {
    assert!(is_dns_label("a"));
    assert!(is_dns_label(&"a".repeat(63)));
    assert!(is_dns_label("my-shop1"));
    for bad in [
        String::new(),
        "a".repeat(64),
        "-a".into(),
        "a-".into(),
        "a.b".into(),
        "a_b".into(),
    ] {
        assert!(!is_dns_label(&bad), "{bad}");
    }
}

#[tokio::test]
async fn a_callback_without_iss_connects_when_the_server_does_not_promise_it() {
    let (env, mut world) = (env(), World::new());
    world.asm["authorization_response_iss_parameter_supported"] = json!(false);
    let (to, state) = env.start(&world, &[]).await.unwrap();
    let q = query(&to);
    let grant = env
        .callback(&world, state, &[("code", "code-1"), ("state", &q["state"])])
        .await
        .unwrap();
    assert!(matches!(grant.credential, Credential::Token { .. }));
}

#[tokio::test]
async fn a_metadata_document_that_is_down_is_unavailable_not_missing() {
    for (route, status) in [
        (
            "GET https://mcp.example.com/.well-known/oauth-protected-resource/mcp",
            503,
        ),
        (
            "GET https://auth.example.com/.well-known/oauth-authorization-server",
            429,
        ),
    ] {
        let (env, mut world) = (env(), World::new());
        world.routes.insert(route.into(), (status, String::new()));
        assert!(
            matches!(env.start(&world, &[]).await, Err(Error::Unavailable)),
            "{route} {status}"
        );
    }
}
