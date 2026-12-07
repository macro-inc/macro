use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use bytes::Bytes;
use connector_core::model::ProviderSecrets;
use connector_core::ports::outbound::{Clock, Transport};
use connector_core::provider_def::{AuthDef, ConnectDef, FormCredential};
use rsa::RsaPrivateKey;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::signature::{SignatureEncoding, Signer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::*;
use crate::vendor::{APP_ID_KEY, APP_PRIVATE_KEY, Consent, FakeVendor};
use crate::{Canaries, ManualClock};

const REDIRECT: &str = "https://connect.macro.com/v1/oauth/callback";
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";

#[test]
fn every_mode_builds_with_unique_names() {
    let modes = all();
    let names: BTreeSet<&str> = modes.iter().map(|m| m.name).collect();
    assert_eq!(names.len(), modes.len());
    let defs: Vec<ProviderDef> = modes.iter().filter_map(|m| m.def.clone()).collect();
    for m in &modes {
        match (&m.def, &m.resolved, &m.target) {
            (Some(def), Some(resolved), ConnectTarget::Provider(id)) => {
                assert_eq!(def.id.0, m.name);
                assert_eq!(id, &def.id);
                assert_eq!(resolved.id, def.id);
                let owner = app_owner(m, &defs).expect("a catalog mode");
                assert_eq!(
                    m.profile.name, owner.0,
                    "{}: played by its app's vendor",
                    m.name
                );
            }
            (None, None, ConnectTarget::McpServer(url)) => {
                assert_eq!(Some(m.profile.name.as_str()), url.host_str());
            }
            other => panic!("{}: definition and target disagree: {other:?}", m.name),
        }
    }
}

#[test]
fn the_alias_mode_shares_its_parents_vendor_and_serves_its_own_base_url() {
    let alias = oauth_alias();
    let def = alias.def.as_ref().unwrap();
    assert_eq!(
        def.alias.as_ref().map(|a| a.0.as_str()),
        Some("oauth_pkce_rotating")
    );
    assert!(def.connect.is_none() && def.identify.is_none(), "inherited");
    assert_eq!(alias.profile.name, "oauth_pkce_rotating");
    let all = all();
    let profiles = vendors(&all);
    let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names
            .iter()
            .filter(|n| **n == "oauth_pkce_rotating")
            .count(),
        1,
        "one vendor for the parent and its alias: {names:?}"
    );
    assert_eq!(profiles.len(), all.len() - 1);
}

#[tokio::test]
async fn the_alias_api_answers_under_its_own_base_url_with_the_parents_tokens() {
    let vendor = FakeVendor::new(Arc::new(ManualClock::default()), Canaries::new(3));
    let modes = vec![oauth_pkce_rotating(), oauth_alias()];
    let mut secrets = None;
    for p in vendors(&modes) {
        secrets = Some(vendor.install(p, &Url::parse(REDIRECT).unwrap()));
    }
    let secrets = secrets.unwrap();
    let client = secrets.clients.unwrap().current;
    assert_eq!(client.id.0, "oauth_pkce_rotating-client");
    // A token from the parent's app.
    let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER.as_bytes()));
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &client.id.0)
        .append_pair("redirect_uri", REDIRECT)
        .append_pair("state", "s1")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");
    let back = vendor.browse(&url, &Consent::approve("alice")).unwrap();
    let code = back
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.into_owned())
        .unwrap();
    let secret = client.secret.unwrap().0;
    let (status, body) = send_json(
        &vendor,
        form_request(
            "https://oauth2.googleapis.com/token",
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", REDIRECT),
                ("code_verifier", VERIFIER),
                ("client_id", &client.id.0),
                ("client_secret", &secret),
            ],
            None,
        ),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_owned();
    let get = |u: &str| {
        http::Request::get(u)
            .header("authorization", format!("Bearer {token}"))
            .body(Bytes::new())
            .unwrap()
    };
    // The inherited identify request, under the alias's base URL.
    let (status, body) = send_json(
        &vendor,
        get("https://gmail.googleapis.com/gmail/v1/oauth2/v3/userinfo"),
    )
    .await;
    assert_eq!(
        (status, body["sub"].as_str()),
        (200, Some("alice")),
        "{body}"
    );
    // Any other path under it is an API call; off it, the parent's
    // allowed host still serves base-URL overrides.
    let (status, body) = send_json(
        &vendor,
        get("https://gmail.googleapis.com/gmail/v1/users/me/messages"),
    )
    .await;
    assert_eq!(
        (status, body["path"].as_str()),
        (200, Some("/users/me/messages"))
    );
    let (status, body) = send_json(&vendor, get("https://gmail.googleapis.com/other")).await;
    assert_eq!((status, body["path"].as_str()), (200, Some("/other")));
    assert!(vendor.strays().is_empty());
}

#[test]
fn every_mode_installs_into_one_vendor() {
    let vendor = FakeVendor::new(Arc::new(ManualClock::default()), Canaries::new(1));
    let modes = all();
    for p in vendors(&modes) {
        let name = p.name.clone();
        let secrets = vendor.install(p, &Url::parse(REDIRECT).unwrap());
        let m = modes
            .iter()
            .find(|m| m.name == name || m.profile.name == name)
            .unwrap();
        let has_clients = matches!(
            m.resolved.as_ref().and_then(|d| d.connect.as_ref()),
            Some(ConnectDef::Oauth2Code { .. } | ConnectDef::AppInstall { .. })
        );
        assert_eq!(secrets.clients.is_some(), has_clients, "{}", m.name);
    }
}

#[test]
fn the_catalog_mcp_mode_is_its_own_provider_at_base_url_plus_endpoint() {
    let m = mcp_catalog();
    let api = m.resolved.as_ref().and_then(|d| d.api.as_ref()).unwrap();
    assert_eq!(api.mcp_endpoint.as_deref(), Some("/mcp"));
    assert!(matches!(
        m.resolved.as_ref().and_then(|d| d.connect.as_ref()),
        Some(ConnectDef::McpOauth { .. })
    ));
    assert_eq!(m.profile.name, "mcp_catalog");
    assert!(matches!(m.target, ConnectTarget::Provider(_)));
}

#[test]
fn of_def_plays_an_alias_with_its_owners_vendor() {
    let parent = oauth_pkce_rotating().def.unwrap();
    let alias = oauth_alias().def.unwrap();
    let all = [parent.clone(), alias.clone()];
    let m = of_def("oauth_alias", alias, &all).unwrap();
    assert_eq!(m.profile.name, "oauth_pkce_rotating");
    let own = of_def("oauth_pkce_rotating", parent, &all).unwrap();
    assert_eq!(own.profile.name, "oauth_pkce_rotating");
    let orphan = defs::parse("id: orphan\nname: Orphan\nalias: nowhere\n").unwrap();
    assert!(
        of_def("orphan", orphan, &all)
            .unwrap_err()
            .contains("nowhere")
    );
}

#[test]
fn a_definition_the_vendor_cant_play_is_refused() {
    let sigv4 = defs::parse(
        r#"
id: aws
name: AWS
connect:
  kind: form
  credential: signing_secret
  fields:
    - { name: key_id, label: Key ID }
    - { name: secret, label: Secret, secret: true }
    - { name: region, label: Region, config: true }
api: { base_url: "https://sts.{region}.amazonaws.com", auth: { kind: sigv4, service: sts } }
identify: { request: GET /, account_id: /Account, label: /Arn }
"#,
    )
    .unwrap();
    assert!(Profile::from_def(&sigv4).unwrap_err().contains("SigV4"));
    let mut def = oauth_code().def.unwrap();
    if let Some(api) = def.api.as_mut() {
        api.auth = AuthDef::Basic;
    }
    assert!(
        Profile::from_def(&def).is_err(),
        "basic can't carry a token"
    );
    let unresolved = oauth_alias().def.unwrap();
    assert!(
        Profile::from_def(&unresolved)
            .unwrap_err()
            .contains("resolve"),
        "an alias's profile comes from its resolved definition"
    );
    // An MCP endpoint is played for MCP authorization and OAuth code (an
    // own-client MCP server), not for a typed key.
    let mut rest_mcp = api_key().def.unwrap();
    if let Some(api) = rest_mcp.api.as_mut() {
        api.mcp_endpoint = Some("/mcp".into());
    }
    assert!(
        Profile::from_def(&rest_mcp)
            .unwrap_err()
            .contains("mcp_endpoint")
    );
    let mut no_endpoint = mcp_catalog().def.unwrap();
    if let Some(api) = no_endpoint.api.as_mut() {
        api.mcp_endpoint = None;
    }
    assert!(
        Profile::from_def(&no_endpoint)
            .unwrap_err()
            .contains("mcp_endpoint")
    );
}

/// Fills `{key}` placeholders from `config`.
fn fill(template: &str, config: &BTreeMap<String, String>) -> String {
    config.iter().fold(template.to_owned(), |t, (k, v)| {
        t.replace(&format!("{{{k}}}"), v)
    })
}

/// What the hand-made connection signs its calls with.
enum Cred {
    Token(String),
    Key(String),
    Basic(String, String),
}

fn form_request(
    url: &str,
    pairs: &[(&str, &str)],
    basic: Option<(&str, &str)>,
) -> http::Request<Bytes> {
    let mut req =
        http::Request::post(url).header("content-type", "application/x-www-form-urlencoded");
    if let Some((id, secret)) = basic {
        req = req.header(
            "authorization",
            format!("Basic {}", STANDARD.encode(format!("{id}:{secret}"))),
        );
    }
    let text = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish();
    req.body(Bytes::from(text)).unwrap()
}

async fn send_json(vendor: &FakeVendor, req: http::Request<Bytes>) -> (u16, Value) {
    let res = vendor.send(req).await.expect("the vendor answers");
    let body = serde_json::from_slice(res.body()).unwrap_or(Value::Null);
    (res.status().as_u16(), body)
}

fn app_jwt(secrets: &ProviderSecrets, now: u64) -> String {
    let key = RsaPrivateKey::from_pkcs1_pem(&secrets.keys[APP_PRIVATE_KEY].0).unwrap();
    let b64 = |v: &Value| URL_SAFE_NO_PAD.encode(v.to_string());
    let iss = &secrets.keys[APP_ID_KEY].0;
    let msg = format!(
        "{}.{}",
        b64(&json!({ "alg": "RS256", "typ": "JWT" })),
        b64(&json!({ "iat": now - 60, "exp": now + 540, "iss": iss }))
    );
    let sig = SigningKey::<Sha256>::new(key)
        .sign(msg.as_bytes())
        .to_bytes();
    format!("{msg}.{}", URL_SAFE_NO_PAD.encode(sig))
}

/// Connects `account` by hand as the resolved definition `def` says, then
/// makes the identify call under its base URL; the vendor must answer with
/// the account at the pointers.
async fn round_trip(def: &ProviderDef, account: &str, label: &str) {
    let clock = Arc::new(ManualClock::default());
    let vendor = FakeVendor::new(clock.clone(), Canaries::new(5));
    let profile = Profile::from_def(def).unwrap_or_else(|e| panic!("{e}"));
    let name = profile.name.clone();
    let secrets = vendor.install(profile, &Url::parse(REDIRECT).unwrap());
    let mut config: BTreeMap<String, String> = BTreeMap::new();
    let typed = |field: &str| {
        vendor
            .typed(&name, account, field)
            .unwrap_or_else(|| panic!("{name}: {account} types nothing into {field}"))
    };
    let client = secrets.clients.as_ref().map(|c| c.current.clone());
    let client_basic = client.as_ref().and_then(|c| match c.auth {
        connector_core::model::ClientAuth::Basic => {
            Some((c.id.0.clone(), c.secret.as_ref().unwrap().0.clone()))
        }
        _ => None,
    });

    let api = def.api.as_ref().unwrap();
    let identify = def.identify.as_ref().unwrap();
    let cred = match def.connect.as_ref().unwrap() {
        ConnectDef::Oauth2Code {
            authorize_url,
            token_url,
            scopes,
            pkce,
            params,
            ask_first,
            token_path,
            token_config,
            ..
        } => {
            for f in ask_first.iter().filter(|f| f.config) {
                config.insert(f.name.clone(), typed(&f.name));
            }
            let client = client.clone().unwrap();
            let mut url = Url::parse(&fill(authorize_url, &config)).unwrap();
            {
                let mut q = url.query_pairs_mut();
                q.append_pair("response_type", "code")
                    .append_pair("client_id", &client.id.0)
                    .append_pair("redirect_uri", REDIRECT)
                    .append_pair("state", "s1");
                if !scopes.is_empty() {
                    let joined: Vec<&str> = scopes.iter().map(|s| s.0.as_str()).collect();
                    q.append_pair("scope", &joined.join(" "));
                }
                if *pkce {
                    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER.as_bytes()));
                    q.append_pair("code_challenge", &challenge)
                        .append_pair("code_challenge_method", "S256");
                }
                q.extend_pairs(params);
            }
            let back = vendor.browse(&url, &Consent::approve(account)).unwrap();
            let code = back
                .query_pairs()
                .find(|(k, _)| k == "code")
                .map(|(_, v)| v.into_owned())
                .unwrap();
            let mut form = vec![
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", REDIRECT),
            ];
            if *pkce {
                form.push(("code_verifier", VERIFIER));
            }
            let secret = client
                .secret
                .as_ref()
                .map(|s| s.0.clone())
                .unwrap_or_default();
            let basic = client_basic.as_ref().map(|(i, s)| (i.as_str(), s.as_str()));
            if basic.is_none() {
                form.extend([
                    ("client_id", client.id.0.as_str()),
                    ("client_secret", secret.as_str()),
                ]);
            }
            let (status, body) = send_json(
                &vendor,
                form_request(&fill(token_url, &config), &form, basic),
            )
            .await;
            assert_eq!(status, 200, "{name}: token: {body}");
            let pointer = format!(
                "/{}",
                token_path
                    .as_deref()
                    .unwrap_or("access_token")
                    .replace('.', "/")
            );
            for (k, p) in token_config {
                let v = body.pointer(p).and_then(Value::as_str).unwrap();
                config.insert(k.clone(), v.to_owned());
            }
            Cred::Token(
                body.pointer(&pointer)
                    .and_then(Value::as_str)
                    .unwrap()
                    .to_owned(),
            )
        }
        ConnectDef::AppInstall {
            install_url,
            token_url,
            ..
        } => {
            let mut url = Url::parse(install_url).unwrap();
            url.query_pairs_mut().append_pair("state", "s1");
            let back = vendor.browse(&url, &Consent::approve(account)).unwrap();
            let id = back
                .query_pairs()
                .find(|(k, _)| k == "installation_id")
                .map(|(_, v)| v.into_owned())
                .unwrap();
            config.insert("installation_id".into(), id);
            let req = http::Request::post(fill(token_url, &config))
                .header(
                    "authorization",
                    format!("Bearer {}", app_jwt(&secrets, clock.now())),
                )
                .body(Bytes::new())
                .unwrap();
            let (status, body) = send_json(&vendor, req).await;
            assert_eq!(status, 201, "{name}: mint: {body}");
            Cred::Token(body["token"].as_str().unwrap().to_owned())
        }
        ConnectDef::Form { fields, credential } => {
            for f in fields.iter().filter(|f| f.config) {
                config.insert(f.name.clone(), typed(&f.name));
            }
            match credential {
                FormCredential::Key => {
                    let key = fields.iter().find(|f| !f.config).unwrap();
                    Cred::Key(typed(&key.name))
                }
                FormCredential::Basic => Cred::Basic(typed("username"), typed("password")),
                FormCredential::ClientCredentials { token_url } => {
                    let (id, secret) = (typed("client_id"), typed("client_secret"));
                    let req = form_request(
                        &fill(token_url, &config),
                        &[("grant_type", "client_credentials")],
                        Some((&id, &secret)),
                    );
                    let (status, body) = send_json(&vendor, req).await;
                    assert_eq!(status, 200, "{name}: client credentials: {body}");
                    Cred::Token(body["access_token"].as_str().unwrap().to_owned())
                }
                FormCredential::SigningSecret => unreachable!("refused by from_def"),
            }
        }
        ConnectDef::McpOauth { .. } => return,
    };

    let (method, target) = identify.request.split_once(' ').unwrap();
    let base = fill(&api.base_url, &config);
    let mut url = Url::parse(&format!("{}{target}", base.trim_end_matches('/'))).unwrap();
    let mut req = http::Request::builder().method(method);
    let token = match &cred {
        Cred::Token(t) | Cred::Key(t) => t.clone(),
        Cred::Basic(..) => String::new(),
    };
    match (&api.auth, &cred) {
        (AuthDef::Bearer, _) => req = req.header("authorization", format!("Bearer {token}")),
        (AuthDef::Header { name, template }, _) => {
            req = req.header(name.as_str(), template.replace("{token}", &token));
        }
        (AuthDef::Query { name }, _) => {
            url.query_pairs_mut().append_pair(name, &token);
        }
        (AuthDef::Basic, Cred::Basic(u, p)) => {
            req = req.header(
                "authorization",
                format!("Basic {}", STANDARD.encode(format!("{u}:{p}"))),
            );
        }
        (AuthDef::Basic, _) => {
            req = req.header(
                "authorization",
                format!("Basic {}", STANDARD.encode(format!("{token}:"))),
            );
        }
        (AuthDef::Sigv4 { .. }, _) => unreachable!("refused by from_def"),
    }
    for (k, v) in &api.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    let (status, body) =
        send_json(&vendor, req.uri(url.as_str()).body(Bytes::new()).unwrap()).await;
    assert_eq!(status, 200, "{name}: identify: {body}");
    assert_eq!(
        body.pointer(&identify.account_id),
        Some(&json!(account)),
        "{name}: account ID in {body}"
    );
    if identify.label != identify.account_id {
        assert_eq!(body.pointer(&identify.label), Some(&json!(label)), "{name}");
    }
    for (k, p) in &identify.config {
        assert!(
            body.pointer(p)
                .and_then(Value::as_str)
                .is_some_and(|v| !v.is_empty()),
            "{name}: identify config {k} at {p}"
        );
    }
    assert!(
        vendor.strays().is_empty(),
        "{name}: strays {:?}",
        vendor.strays()
    );
}

#[tokio::test]
async fn from_def_round_trips_every_mode_definition() {
    let defs: Vec<ProviderDef> = all().into_iter().filter_map(|m| m.resolved).collect();
    assert_eq!(defs.len(), 10);
    for def in &defs {
        round_trip(def, "bob", "Bob").await;
    }
}

#[tokio::test]
async fn from_def_fills_placeholders_from_fields_and_patterns() {
    let def = defs::parse(
        r#"
id: desk
name: Desk
connect:
  kind: form
  credential: key
  fields:
    - { name: subdomain, label: Subdomain, config: true, pattern: "[a-z]+" }
    - { name: token, label: API token, secret: true }
api:
  base_url: "https://{subdomain}.desk.example.com/api/v2"
  auth: { kind: header, name: Authorization, template: "Token token={token}" }
identify: { request: GET /users/me.json, account_id: /user/id, label: /user/name, config: { org: /user/org } }
"#,
    )
    .unwrap();
    round_trip(&def, "alice", "Alice").await;
    let profile = Profile::from_def(&def).unwrap();
    let vendor = FakeVendor::new(Arc::new(ManualClock::default()), Canaries::new(1));
    vendor.install(profile, &Url::parse(REDIRECT).unwrap());
    assert_eq!(
        vendor.typed("desk", "alice", "subdomain").as_deref(),
        Some("alice"),
        "the first candidate that fits the pattern"
    );
}

#[tokio::test]
async fn a_path_segment_placeholder_in_the_base_url_is_filled_per_account() {
    let def = defs::parse(
        r#"
id: tenant_api
name: Tenant API
connect:
  kind: form
  credential: key
  fields:
    - { name: tenant, label: Tenant, config: true, pattern: "[a-z-]+" }
    - { name: key, label: Key, secret: true }
api:
  base_url: "https://api.tenant.example.com/t/{tenant}/v2"
  auth: { kind: bearer }
identify: { request: GET /me, account_id: /id, label: /name }
"#,
    )
    .unwrap();
    round_trip(&def, "alice", "Alice").await;
    let vendor = FakeVendor::new(Arc::new(ManualClock::default()), Canaries::new(2));
    vendor.install(
        Profile::from_def(&def).unwrap(),
        &Url::parse(REDIRECT).unwrap(),
    );
    let alice_tenant = vendor.typed("tenant_api", "alice", "tenant").unwrap();
    let bob_key = vendor.typed("tenant_api", "bob", "key").unwrap();
    let req = |tenant: &str, key: &str| {
        http::Request::get(format!("https://api.tenant.example.com/t/{tenant}/v2/me"))
            .header("authorization", format!("Bearer {key}"))
            .body(Bytes::new())
            .unwrap()
    };
    let bob_tenant = vendor.typed("tenant_api", "bob", "tenant").unwrap();
    let (status, body) = send_json(&vendor, req(&bob_tenant, &bob_key)).await;
    assert_eq!((status, body["id"].as_str()), (200, Some("bob")), "{body}");
    let (status, _) = send_json(&vendor, req(&alice_tenant, &bob_key)).await;
    assert_eq!(status, 401, "bob's key is good only under bob's tenant");
    let (status, _) = send_json(
        &vendor,
        http::Request::get("https://api.tenant.example.com/other/me")
            .header("authorization", format!("Bearer {bob_key}"))
            .body(Bytes::new())
            .unwrap(),
    )
    .await;
    assert_eq!(status, 404, "off the base path");
}
