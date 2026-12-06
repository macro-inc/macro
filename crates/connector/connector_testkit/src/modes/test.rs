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
    for m in &modes {
        match (&m.def, &m.target) {
            (Some(def), ConnectTarget::Provider(id)) => {
                assert_eq!(def.id.0, m.name);
                assert_eq!(id, &def.id);
                assert_eq!(m.profile.name, m.name);
            }
            (None, ConnectTarget::McpServer(url)) => {
                assert_eq!(Some(m.profile.name.as_str()), url.host_str());
            }
            other => panic!("{}: definition and target disagree: {other:?}", m.name),
        }
    }
}

#[test]
fn every_mode_installs_into_one_vendor() {
    let vendor = FakeVendor::new(Arc::new(ManualClock::default()), Canaries::new(1));
    for m in all() {
        let secrets = vendor.install(m.profile, &Url::parse(REDIRECT).unwrap());
        let has_clients = matches!(
            m.def.as_ref().map(|d| &d.connect),
            Some(ConnectDef::Oauth2Code { .. } | ConnectDef::AppInstall { .. })
        );
        assert_eq!(secrets.clients.is_some(), has_clients, "{}", m.name);
    }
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
api: { hosts: ["sts.{region}.amazonaws.com"], auth: { kind: sigv4, service: sts } }
identify: { request: GET /, account_id: /Account, label: /Arn }
"#,
    )
    .unwrap();
    assert!(Profile::from_def(&sigv4).unwrap_err().contains("SigV4"));
    let mut def = oauth_code().def.unwrap();
    def.api.auth = AuthDef::Basic;
    assert!(
        Profile::from_def(&def).is_err(),
        "basic can't carry a token"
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

/// Connects `account` by hand as the definition says, then makes the
/// identify call; the vendor must answer with the account at the pointers.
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

    let cred = match &def.connect {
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

    let (method, target) = def.identify.request.split_once(' ').unwrap();
    let host = fill(&def.api.hosts[0], &config);
    let base = fill(&def.api.base_path, &config);
    let mut url = Url::parse(&format!("https://{host}{base}{target}")).unwrap();
    let mut req = http::Request::builder().method(method);
    let token = match &cred {
        Cred::Token(t) | Cred::Key(t) => t.clone(),
        Cred::Basic(..) => String::new(),
    };
    match (&def.api.auth, &cred) {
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
    for (k, v) in &def.api.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    let (status, body) =
        send_json(&vendor, req.uri(url.as_str()).body(Bytes::new()).unwrap()).await;
    assert_eq!(status, 200, "{name}: identify: {body}");
    assert_eq!(
        body.pointer(&def.identify.account_id),
        Some(&json!(account)),
        "{name}: account ID in {body}"
    );
    if def.identify.label != def.identify.account_id {
        assert_eq!(
            body.pointer(&def.identify.label),
            Some(&json!(label)),
            "{name}"
        );
    }
    for (k, p) in &def.identify.config {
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
    let defs: Vec<ProviderDef> = all().into_iter().filter_map(|m| m.def).collect();
    assert_eq!(defs.len(), 8);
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
  hosts: ["{subdomain}.desk.example.com"]
  base_path: /api/v2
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
