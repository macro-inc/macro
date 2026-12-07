//! The catalog's tests. Every network call goes to `FakeNet`, which records
//! what it was sent and answers from a closure.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use bytes::Bytes;
use sha2::{Digest, Sha256};
use url::Url;

use super::build::{Inputs, Problem, build};
use super::call::{QuerySigner, standard_verdict};
use super::hooks::{Hook, Hooks};
use super::oauth::{RefreshToken, Rfc7009, TokenEndpoint, TokenStyle};
use super::sigv4::{Sigv4Signer, hex, hmac};
use super::template::{
    HostPattern, PathTemplate, UrlTemplate, ValueKind, check_caller_path, is_name,
};
use super::*;
use crate::conventions::{ISSUING_CLIENT_KEY, session_of_state};
use crate::mcp::challenge::bearer;
use crate::model::{
    Body, ClientAuth, ClientId, ClientSet, ConnectionId, Credential, FlowState, Input, MacroUserId,
    OAuthClient, ProviderKind, Scope, Secret, SessionId, Step,
};
use crate::ports::outbound::{ClientRegistry, Ids, Transport};
use crate::provider::{
    Advance, ConnectContext, ConnectMethod, Refreshed, Refresher, Revoker, Signer, Upstream,
    Verdict,
};

const NOW: u64 = 1_800_000_000;
const CALLBACK: &str = "https://connect.example.com/v1/oauth/callback";

// ---------- fakes ----------

#[derive(Clone, Debug)]
struct Seen {
    method: String,
    url: String,
    headers: http::HeaderMap,
    body: String,
}

impl Seen {
    fn form(&self) -> BTreeMap<String, String> {
        url::form_urlencoded::parse(self.body.as_bytes())
            .into_owned()
            .collect()
    }

    fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).expect("a JSON body")
    }

    fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .map(|v| v.to_str().expect("ascii"))
            .unwrap_or("")
    }
}

type Handler = Box<dyn Fn(&Seen) -> http::Response<Bytes> + Send + Sync>;

struct FakeNet {
    handler: Handler,
    seen: Mutex<Vec<Seen>>,
}

impl FakeNet {
    fn new(f: impl Fn(&Seen) -> http::Response<Bytes> + Send + Sync + 'static) -> Self {
        FakeNet {
            handler: Box::new(f),
            seen: Mutex::new(vec![]),
        }
    }

    fn offline() -> Self {
        FakeNet::new(|r| panic!("nothing should be sent, but got {} {}", r.method, r.url))
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl Transport for FakeNet {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        let seen = Seen {
            method: req.method().to_string(),
            url: req.uri().to_string(),
            headers: req.headers().clone(),
            body: String::from_utf8(req.body().to_vec()).expect("utf-8 body"),
        };
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(seen.clone());
        Ok((self.handler)(&seen))
    }

    async fn stream(&self, _req: http::Request<Bytes>) -> Result<http::Response<Body>> {
        Err(Error::Unavailable)
    }
}

fn reply(status: u16, body: &str) -> http::Response<Bytes> {
    http::Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Bytes::from(body.to_owned()))
        .expect("response")
}

struct At(u64);

impl Clock for At {
    fn now(&self) -> u64 {
        self.0
    }
}

/// Seeded-looking ids: tokens are 43 URL-safe characters, distinct per call.
struct CountingIds(AtomicU64);

impl Ids for CountingIds {
    fn connection_id(&self) -> ConnectionId {
        ConnectionId("conn_1".into())
    }
    fn session_id(&self) -> SessionId {
        SessionId("s1".into())
    }
    fn token(&self, bytes: usize) -> String {
        let n = self.0.fetch_add(1, Ordering::Relaxed);
        URL_SAFE_NO_PAD.encode(Sha256::digest(n.to_be_bytes()))[..bytes.max(43)].to_owned()
    }
}

/// The secrets a test installs, by provider ID.
struct StaticSecrets(BTreeMap<String, ProviderSecrets>);

#[async_trait]
impl Secrets for StaticSecrets {
    async fn provider(&self, id: &ProviderId) -> Result<ProviderSecrets> {
        self.0.get(&id.0).cloned().ok_or(Error::NotFound)
    }
}

struct NoClients;

#[async_trait]
impl ClientRegistry for NoClients {
    async fn current(&self, _: &Url) -> Result<Option<OAuthClient>> {
        Ok(None)
    }
    async fn get(&self, _: &Url, _: &ClientId) -> Result<Option<OAuthClient>> {
        Ok(None)
    }
    async fn put_if_absent(&self, _: &Url, client: OAuthClient) -> Result<OAuthClient> {
        Ok(client)
    }
}

/// What the pipelines hand `Identify`: requests through the spec's host lock
/// and signer.
struct SpecUpstream<'a> {
    spec: &'a ProviderSpec,
    credential: &'a Credential,
    config: &'a ConnectionConfig,
    http: &'a dyn Transport,
}

#[async_trait]
impl Upstream for SpecUpstream<'_> {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        let (mut parts, body) = req.into_parts();
        let url = self.spec.endpoints.resolve(self.config, &parts.uri)?;
        parts.uri = url.as_str().parse().map_err(|_| Error::Unavailable)?;
        let mut req = http::Request::from_parts(parts, body);
        self.spec
            .signer
            .sign(self.credential, self.config, &mut req)?;
        self.http.send(req).await
    }
}

// ---------- helpers ----------

fn clock() -> Arc<dyn Clock> {
    Arc::new(At(NOW))
}

fn client(id: &str, secret: &str, auth: ClientAuth) -> OAuthClient {
    OAuthClient {
        id: ClientId(id.into()),
        secret: Some(Secret(secret.into())),
        auth,
    }
}

fn oauth_secrets() -> ProviderSecrets {
    ProviderSecrets {
        clients: Some(ClientSet {
            current: client("cid", "csecret", ClientAuth::Basic),
            retired: vec![client("old-cid", "old-secret", ClientAuth::Post)],
        }),
        keys: BTreeMap::new(),
    }
}

fn config(pairs: &[(&str, &str)]) -> ConnectionConfig {
    ConnectionConfig(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    )
}

fn token(access: &str, refresh: Option<&str>) -> Credential {
    Credential::Token {
        access: Secret(access.into()),
        refresh: refresh.map(|r| Secret(r.into())),
        expires_at: None,
    }
}

fn parse(def: &str) -> ProviderDef {
    serde_yaml::from_str(def).unwrap_or_else(|e| panic!("{e}"))
}

fn build_with(
    def: &str,
    s: &ProviderSecrets,
    hooks: &Hooks,
) -> std::result::Result<ProviderSpec, Vec<Problem>> {
    let clock = clock();
    build(
        &parse(def),
        &Inputs {
            secrets: s,
            hooks,
            clock: &clock,
        },
    )
}

fn spec(def: &str, s: &ProviderSecrets) -> ProviderSpec {
    build_with(def, s, &Hooks::builtin()).unwrap_or_else(|e| panic!("{e:#?}"))
}

fn errors(def: &str, s: &ProviderSecrets) -> Vec<Problem> {
    match build_with(def, s, &Hooks::builtin()) {
        Ok(_) => panic!("the definition should not build"),
        Err(list) => list,
    }
}

fn has(errs: &[Problem], at: &str, problem: &str) -> bool {
    errs.iter()
        .any(|e| e.at.starts_with(at) && e.problem.contains(problem))
}

struct Ctx {
    callback: Url,
    session: SessionId,
    user: MacroUserId,
    scopes: Vec<Scope>,
    ids: CountingIds,
}

impl Ctx {
    fn new() -> Self {
        Ctx {
            callback: Url::parse(CALLBACK).expect("url"),
            session: SessionId("s1".into()),
            user: macro_user_id::user_id::MacroUserIdStr::try_from_email("ada@example.com")
                .expect("a user"),
            scopes: vec![],
            ids: CountingIds(AtomicU64::new(0)),
        }
    }

    fn with<'a>(&'a self, http: &'a dyn Transport) -> ConnectContext<'a> {
        ConnectContext {
            session: &self.session,
            user: &self.user,
            scopes: &self.scopes,
            callback: &self.callback,
            http,
            ids: &self.ids,
        }
    }
}

fn form(pairs: &[(&str, &str)]) -> Input {
    Input::Form(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), Secret((*v).to_owned())))
            .collect(),
    )
}

fn callback(pairs: &[(&str, &str)]) -> Input {
    Input::Callback(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    )
}

fn query(url: &Url) -> BTreeMap<String, String> {
    url.query_pairs().into_owned().collect()
}

fn uri(p: &str) -> http::Uri {
    p.parse().expect("uri")
}

async fn start(spec: &ProviderSpec, ctx: &ConnectContext<'_>) -> (Step, FlowState) {
    match spec
        .connect
        .advance(ctx, FlowState::default(), Input::Start)
        .await
    {
        Ok(Advance::Show(step, st)) => (step, st),
        Ok(Advance::Done(_)) => panic!("done on start"),
        Err(e) => panic!("start: {e:?}"),
    }
}

async fn redirect_of(spec: &ProviderSpec, ctx: &ConnectContext<'_>) -> (Url, FlowState) {
    match start(spec, ctx).await {
        (Step::Redirect(url), st) => (url, st),
        (other, _) => panic!("expected a redirect, got {other:?}"),
    }
}

// ---------- definitions ----------

const SHOPIFY: &str = r#"
id: shopify
name: Shopify
connect:
  kind: oauth2_code
  authorize_url: "https://{shop}.myshopify.com/admin/oauth/authorize"
  token_url: "https://{shop}.myshopify.com/admin/oauth/access_token"
  scopes: [read_orders]
  pkce: true
  ask_first:
    - { name: shop, label: Shop name, config: true }
api:
  base_url: "https://{shop}.myshopify.com/admin/api/2025-10"
  auth: { kind: header, name: X-Shopify-Access-Token, template: "{token}" }
identify: { request: GET /shop.json, account_id: /shop/id, label: /shop/name }
"#;

const NOTION: &str = r#"
id: notion
name: Notion
connect:
  kind: oauth2_code
  authorize_url: https://api.notion.com/v1/oauth/authorize?owner=user
  token_url: https://api.notion.com/v1/oauth/token
  revoke_url: https://api.notion.com/v1/oauth/revoke
api:
  base_url: https://api.notion.com/
  auth: { kind: bearer }
  headers: { Notion-Version: "2022-06-28" }
identify:
  request: GET /v1/users/me
  account_id: /bot/owner/user/id
  label: /bot/workspace_name
  config: { workspace_id: /bot/workspace_id }
"#;

const SLACK: &str = r#"
id: slack
name: Slack
connect:
  kind: oauth2_code
  authorize_url: https://slack.com/oauth/v2/authorize
  token_url: https://slack.com/api/oauth.v2.access
  token_path: authed_user.access_token
  token_config: { team_id: /team/id }
api:
  base_url: https://slack.com/api
  auth: { kind: bearer }
identify: { request: GET /auth.test, account_id: /user_id, label: /team }
hooks: { classify: slack_ok_false }
"#;

const GOOGLE: &str = r#"
id: google
name: Google
scope_descriptions: { email: Your email address }
connect:
  kind: oauth2_code
  authorize_url: https://accounts.google.com/o/oauth2/v2/auth
  token_url: https://oauth2.googleapis.com/token
  revoke_url: https://oauth2.googleapis.com/revoke
  scopes: [openid, email]
  pkce: true
  params: { access_type: offline }
api:
  base_url: https://www.googleapis.com
  allowed_hosts: [gmail.googleapis.com]
  auth: { kind: bearer }
identify: { request: GET /oauth2/v3/userinfo, account_id: /sub, label: /email }
hooks: { classify: google_rate_limit }
"#;

const GITHUB_APP: &str = r#"
id: github-app
name: GitHub
connect:
  kind: app_install
  install_url: https://github.com/apps/macro/installations/new
  token_url: "https://api.github.com/app/installations/{installation_id}/access_tokens"
api:
  base_url: https://api.github.com
  auth: { kind: bearer }
identify:
  request: GET /installation/repositories?per_page=1
  account_id: /repositories/0/owner/id
  label: /repositories/0/owner/login
"#;

/// The testkit's throwaway app key (PKCS#1 DER), only for tests.
const TEST_APP_KEY_DER: &[u8] =
    include_bytes!("../../../../connector_testkit/fixtures/keys/github_app.der");

/// The test app key as PEM, as GitHub hands it out.
fn test_app_key() -> rsa::RsaPrivateKey {
    use rsa::pkcs1::DecodeRsaPrivateKey;
    rsa::RsaPrivateKey::from_pkcs1_der(TEST_APP_KEY_DER).expect("a PKCS#1 DER key")
}

fn test_app_pem() -> String {
    use rsa::pkcs1::EncodeRsaPrivateKey;
    test_app_key()
        .to_pkcs1_pem(rsa::pkcs1::LineEnding::LF)
        .expect("PEM")
        .to_string()
}

// =====================================================================
// OAuth 2.0 code flow
// =====================================================================

#[tokio::test]
async fn a_full_oauth_code_flow_runs_through_advance() {
    let net = FakeNet::new(|r| {
        assert_eq!(
            r.url,
            "https://cool-shop.myshopify.com/admin/oauth/access_token"
        );
        reply(
            200,
            r#"{"access_token":"shpat_1","refresh_token":"r1","expires_in":3600,"scope":"read_orders"}"#,
        )
    });
    let spec = spec(SHOPIFY, &oauth_secrets());
    let c = Ctx::new();
    let ctx = c.with(&net);

    // 1. The page opens: ask for the shop first.
    let (Step::Form(fields), st) = start(&spec, &ctx).await else {
        panic!("expected the shop form")
    };
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].name, "shop");

    // 2. The shop is typed (tidied to one lowercase label): redirect to that
    //    shop's consent screen.
    let Ok(Advance::Show(Step::Redirect(url), st)) = spec
        .connect
        .advance(&ctx, st, form(&[("shop", "  Cool-Shop ")]))
        .await
    else {
        panic!("expected a redirect")
    };
    assert_eq!(url.host_str(), Some("cool-shop.myshopify.com"));
    assert_eq!(url.path(), "/admin/oauth/authorize");
    let q = query(&url);
    assert_eq!(q["response_type"], "code");
    assert_eq!(q["client_id"], "cid");
    assert_eq!(q["redirect_uri"], CALLBACK);
    assert_eq!(q["scope"], "read_orders");
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(
        session_of_state(&q["state"]),
        Some(SessionId("s1".into())),
        "the state names the session"
    );
    assert!(net.seen().is_empty());

    // 3. The browser comes back: exchange the code.
    let cb = callback(&[
        ("state", &q["state"]),
        ("code", "c0de"),
        ("shop", "cool-shop.myshopify.com"),
    ]);
    let Ok(Advance::Done(grant)) = spec.connect.advance(&ctx, st, cb).await else {
        panic!("expected Done")
    };
    let Credential::Token {
        access,
        refresh,
        expires_at,
    } = &grant.credential
    else {
        panic!("expected a token")
    };
    assert_eq!(access.0, "shpat_1");
    assert_eq!(refresh.as_ref().map(|r| r.0.as_str()), Some("r1"));
    assert_eq!(*expires_at, Some(NOW + 3600));
    assert_eq!(grant.config, config(&[("shop", "cool-shop")]));
    assert_eq!(grant.scopes, vec![Scope("read_orders".into())]);
    assert_eq!(grant.client, Some(ClientId("cid".into())));

    let sent = net.seen();
    assert_eq!(sent.len(), 1);
    let f = sent[0].form();
    assert_eq!(f["grant_type"], "authorization_code");
    assert_eq!(f["code"], "c0de");
    assert_eq!(f["redirect_uri"], CALLBACK);
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(f["code_verifier"].as_bytes())),
        q["code_challenge"],
        "PKCE S256"
    );
    assert_eq!(
        sent[0].header("authorization"),
        format!("Basic {}", STANDARD.encode("cid:csecret"))
    );
    assert_eq!(sent[0].header("accept"), "application/json");
    assert!(
        !f.contains_key("client_secret"),
        "one client auth method only"
    );

    // Calls with the new connection route to the shop and carry the token.
    let url = spec
        .endpoints
        .resolve(&grant.config, &uri("/shop.json"))
        .expect("resolves");
    assert_eq!(
        url.as_str(),
        "https://cool-shop.myshopify.com/admin/api/2025-10/shop.json"
    );
    let mut req = http::Request::get(url.as_str())
        .body(Bytes::new())
        .expect("request");
    spec.signer
        .sign(&grant.credential, &grant.config, &mut req)
        .expect("signs");
    assert_eq!(req.headers()["x-shopify-access-token"], "shpat_1");
}

#[tokio::test]
async fn a_callback_with_the_wrong_state_is_refused_before_any_exchange() {
    let net = FakeNet::offline();
    let spec = spec(NOTION, &oauth_secrets());
    let c = Ctx::new();
    let ctx = c.with(&net);
    let (url, st) = redirect_of(&spec, &ctx).await;
    assert_eq!(
        query(&url)["owner"],
        "user",
        "the template's own query is kept"
    );
    assert!(
        !query(&url).contains_key("code_challenge"),
        "pkce is off for this provider"
    );
    for cb in [
        callback(&[("state", "forged"), ("code", "x")]),
        callback(&[("code", "x")]),
    ] {
        let err = spec.connect.advance(&ctx, st.clone(), cb).await.err();
        assert!(
            matches!(&err, Some(Error::Invalid(m)) if m.contains("state")),
            "{err:?}"
        );
    }
    // A callback the session never asked for (no redirect yet).
    let err = spec
        .connect
        .advance(
            &ctx,
            FlowState::default(),
            callback(&[("state", ""), ("code", "x")]),
        )
        .await
        .err();
    assert!(matches!(err, Some(Error::Invalid(_))));
}

#[tokio::test]
async fn an_error_from_the_consent_screen_ends_the_flow() {
    let net = FakeNet::offline();
    let spec = spec(NOTION, &oauth_secrets());
    let c = Ctx::new();
    let ctx = c.with(&net);
    let (url, st) = redirect_of(&spec, &ctx).await;
    let cb = callback(&[("state", &query(&url)["state"]), ("error", "access_denied")]);
    let err = spec.connect.advance(&ctx, st, cb).await.err();
    assert!(matches!(&err, Some(Error::Invalid(m)) if m.contains("access_denied")));
}

#[tokio::test]
async fn requested_scopes_cannot_smuggle_extra_scopes() {
    let net = FakeNet::offline();
    let spec = spec(NOTION, &oauth_secrets());
    let mut c = Ctx::new();
    c.scopes = vec![Scope("read admin".into())];
    let err = spec
        .connect
        .advance(&c.with(&net), FlowState::default(), Input::Start)
        .await
        .err();
    assert!(matches!(err, Some(Error::Invalid(_))));
}

#[tokio::test]
async fn granted_scopes_and_token_config_come_from_the_token_response() {
    let net = FakeNet::new(|_| {
        reply(
            200,
            r#"{"ok":true,"authed_user":{"access_token":"xoxp-1","scope":"search:read,chat:write"},"team":{"id":"T123"}}"#,
        )
    });
    let spec = spec(SLACK, &oauth_secrets());
    let c = Ctx::new();
    let ctx = c.with(&net);
    let (url, st) = redirect_of(&spec, &ctx).await;
    let cb = callback(&[("state", &query(&url)["state"]), ("code", "c")]);
    let Ok(Advance::Done(grant)) = spec.connect.advance(&ctx, st, cb).await else {
        panic!("done")
    };
    assert!(matches!(&grant.credential, Credential::Token { access, .. } if access.0 == "xoxp-1"));
    assert_eq!(
        grant.scopes,
        vec![Scope("search:read".into()), Scope("chat:write".into())]
    );
    assert_eq!(grant.config, config(&[("team_id", "T123")]));

    // Slack's 200 `ok: false` is a refusal, not a token.
    let net = FakeNet::new(|_| reply(200, r#"{"ok":false,"error":"invalid_code"}"#));
    let ctx = c.with(&net);
    let (url, st) = redirect_of(&spec, &ctx).await;
    let cb = callback(&[("state", &query(&url)["state"]), ("code", "c")]);
    let err = spec.connect.advance(&ctx, st, cb).await.err();
    assert!(
        matches!(&err, Some(Error::Invalid(m)) if m.contains("invalid_code")),
        "{err:?}"
    );
}

// =====================================================================
// The host lock
// =====================================================================

#[tokio::test]
async fn an_injected_shop_is_shown_again_with_a_note_before_anything_is_sent() {
    let net = FakeNet::offline();
    let spec = spec(SHOPIFY, &oauth_secrets());
    let c = Ctx::new();
    let ctx = c.with(&net);
    for bad in [
        "evil.com/x",
        "a.evil.com#",
        "evil.com",
        "a.evil.com",
        "x@evil",
        "shop:443",
        "-shop",
        "../x",
        "",
        "shop?x=1",
    ] {
        let (_, st) = start(&spec, &ctx).await;
        match spec.connect.advance(&ctx, st, form(&[("shop", bad)])).await {
            Ok(Advance::Show(Step::Form(fields), _)) => {
                assert!(fields[0].note.is_some(), "{bad:?}: a reason is shown");
            }
            other => panic!("{bad:?} must be refused, got {:?}", other.err()),
        }
    }
    assert!(net.seen().is_empty());
}

#[test]
fn a_bad_value_in_stored_config_is_refused_at_every_call() {
    let spec = spec(SHOPIFY, &oauth_secrets());
    for bad in [
        "a.evil.com#",
        "evil.com/x",
        "evil.com?",
        "UPPER",
        "shop%2eevil",
        "",
    ] {
        assert!(
            spec.endpoints
                .resolve(&config(&[("shop", bad)]), &uri("/shop.json"))
                .is_err(),
            "{bad:?}"
        );
    }
    assert!(
        spec.endpoints
            .resolve(&config(&[]), &uri("/shop.json"))
            .is_err(),
        "missing config"
    );
}

#[test]
fn a_caller_path_cannot_climb_out_of_the_base_path() {
    let spec = spec(SHOPIFY, &oauth_secrets());
    let cfg = config(&[("shop", "cool-shop")]);
    for p in [
        "/../../oauth/access_scopes.json",
        "/%2e%2e/x",
        "/%2E./x",
        "/a/..",
        "/./x",
        "/a/%5c..",
    ] {
        assert!(spec.endpoints.resolve(&cfg, &uri(p)).is_err(), "{p}");
    }
    let ok = spec
        .endpoints
        .resolve(&cfg, &uri("//evil.com/x?y=.."))
        .expect("a path");
    assert_eq!(
        ok.host_str(),
        Some("cool-shop.myshopify.com"),
        "a leading // stays a path"
    );
}

#[test]
fn an_absolute_url_goes_only_to_an_allowed_host_exactly() {
    let spec = spec(GOOGLE, &oauth_secrets());
    let cfg = config(&[]);
    let ok = spec
        .endpoints
        .resolve(
            &cfg,
            &uri("https://gmail.googleapis.com/gmail/v1/users/me?q=x"),
        )
        .expect("an allowed host");
    assert_eq!(
        ok.as_str(),
        "https://gmail.googleapis.com/gmail/v1/users/me?q=x"
    );
    let userinfo = format!("https://{}@gmail.googleapis.com/x", "user");
    for bad in [
        "https://googleapis.com/oauth2/v3/userinfo",
        "http://gmail.googleapis.com/x",
        userinfo.as_str(),
        "https://gmail.googleapis.com:8443/x",
        "https://gmail.googleapis.com./x",
        "https://gmail.googleapis.com.evil.example/x",
        "https://sub.gmail.googleapis.com/x",
        "https://127.0.0.1/x",
        "https://[::1]/x",
        "https://gmail.googleapis.com/a/../b",
        "https://gmail.googleapis.com/a/%2e%2e/b",
    ] {
        let Ok(u) = bad.parse::<http::Uri>() else {
            continue;
        };
        assert!(
            matches!(spec.endpoints.resolve(&cfg, &u), Err(Error::Invalid(_))),
            "{bad}"
        );
    }
    // The base URL's own host is a path under the base, not an override.
    let own = spec
        .endpoints
        .resolve(&cfg, &uri("https://www.googleapis.com/oauth2/v3/userinfo"))
        .expect("the base host");
    assert_eq!(
        own.as_str(),
        "https://www.googleapis.com/oauth2/v3/userinfo"
    );
    // A path goes under the base URL.
    let url = spec
        .endpoints
        .resolve(&cfg, &uri("/oauth2/v3/userinfo"))
        .expect("path");
    assert_eq!(
        url.as_str(),
        "https://www.googleapis.com/oauth2/v3/userinfo"
    );
}

#[test]
fn an_absolute_url_on_the_base_host_is_a_path_under_the_base() {
    let cfg = config(&[]);
    // No base path: the URL as written.
    let notion = spec(NOTION, &oauth_secrets());
    let resolve = |u: &str| notion.endpoints.resolve(&cfg, &uri(u));
    assert_eq!(
        resolve("https://api.notion.com/v1/search?q=x").map(String::from),
        Ok("https://api.notion.com/v1/search?q=x".to_owned())
    );
    assert_eq!(
        resolve("HTTPS://API.NOTION.COM/v1/users/me").map(String::from),
        Ok("https://api.notion.com/v1/users/me".to_owned())
    );
    let userinfo = format!("https://{}@api.notion.com/v1/search", "user");
    for bad in [
        "http://api.notion.com/v1/search",
        "https://api.notion.com:443/v1/search",
        "https://api.notion.com:8443/v1/search",
        userinfo.as_str(),
        "https://api.notion.com./v1/search",
        "https://api.notion.com.evil.example/v1/search",
        "https://evilapi.notion.com/v1/search",
        "https://notion.com/v1/search",
        "https://xn--pi-nmc.notion.com/v1/search",
        "https://xn--api-notion-com.example/v1/search",
        "https://api.notion.co/v1/search",
        "https://api.notion.com/v1/../admin",
        "https://api.notion.com/v1/%2e%2e/admin",
        "https://api.notion.com/v1%5cadmin",
    ] {
        let Ok(u) = bad.parse::<http::Uri>() else {
            continue;
        };
        assert!(
            matches!(notion.endpoints.resolve(&cfg, &u), Err(Error::Invalid(_))),
            "{bad}"
        );
    }

    // A base path: kept once, whether the URL repeats it or not.
    let def = r#"
id: pathed
name: Pathed
connect:
  kind: form
  credential: key
  fields: [{ name: api_key, label: API key, secret: true }]
api: { base_url: https://api.pathed.example.com/v2, auth: { kind: bearer } }
identify: { request: GET /me, account_id: /id, label: /name }
"#;
    let pathed = spec(def, &ProviderSecrets::default());
    let resolve = |u: &str| pathed.endpoints.resolve(&cfg, &uri(u)).map(String::from);
    let want = Ok("https://api.pathed.example.com/v2/items?page=2".to_owned());
    assert_eq!(
        resolve("https://api.pathed.example.com/v2/items?page=2"),
        want
    );
    assert_eq!(resolve("https://api.pathed.example.com/items?page=2"), want);
    assert_eq!(resolve("/items?page=2"), want);
    assert_eq!(
        resolve("https://api.pathed.example.com/v2"),
        Ok("https://api.pathed.example.com/v2/".to_owned())
    );
    // `/v2x` is not under `/v2`: it goes under the base like any path.
    assert_eq!(
        resolve("https://api.pathed.example.com/v2x"),
        Ok("https://api.pathed.example.com/v2/v2x".to_owned())
    );
}

#[test]
fn an_mcp_providers_root_path_is_its_endpoint() {
    let def = r#"
id: own-mcp
name: Own MCP
connect:
  kind: oauth2_code
  authorize_url: https://auth.example.com/authorize
  token_url: https://auth.example.com/token
  pkce: true
  params: { resource: "https://mcp.example.com/mcp" }
api:
  base_url: https://mcp.example.com
  mcp_endpoint: /mcp
  auth: { kind: bearer }
identify: { request: POST /, account_id: /result/serverInfo/name, label: /result/serverInfo/name }
"#;
    let spec = spec(def, &oauth_secrets());
    assert_eq!(spec.info.kind, ProviderKind::Mcp);
    let cfg = config(&[]);
    let at = |p: &str| spec.endpoints.resolve(&cfg, &uri(p)).map(|u| u.to_string());
    assert_eq!(at("/").as_deref(), Ok("https://mcp.example.com/mcp"));
    assert_eq!(at("/other").as_deref(), Ok("https://mcp.example.com/other"));
}

#[test]
fn templates_keep_placeholders_inside_one_label_or_segment() {
    for bad in [
        "{shop}.com",
        "{shop}",
        "{shop}x.myshopify.com",
        "api.example.com:8443",
        "user@api.example.com",
        "Api.Example.com",
    ] {
        assert!(HostPattern::parse(bad).is_err(), "{bad}");
    }
    for bad in [
        "http://api.example.com/x",
        "https://api.example.com/x?a={v}",
        "https://api.example.com/v{n}/x",
        "https://api.example.com/x#y",
        "https://{a}.{b}.com/x",
    ] {
        assert!(UrlTemplate::parse(bad).is_err(), "{bad}");
    }
    assert!(UrlTemplate::parse("https://{a}.b.example.com/ex/{id}/x?k=v").is_ok());
}

#[test]
fn each_value_kind_refuses_what_its_pattern_leaves_out() {
    let cases: [(ValueKind, &[&str], &[&str]); 4] = [
        (
            ValueKind::Numeric,
            &["1", "12345678901234567890"],
            &["", "123456789012345678901", "12a", "abc"],
        ),
        (
            ValueKind::Label,
            &["shop", "my-shop1"],
            &["", "-a", "a-", "A", "a.b"],
        ),
        (
            ValueKind::Segment,
            &["a", "a.b", "x_y~z-1", &"a".repeat(128)],
            &["", ".", "..", "a/b", "a?b", &"a".repeat(129)],
        ),
        (
            ValueKind::Text,
            &["Acme Inc.", &"é".repeat(256)],
            &["", "a\nb", "\u{7f}", &"a".repeat(257)],
        ),
    ];
    for (kind, good, bad) in cases {
        for v in good {
            assert!(kind.check(v), "{kind:?} accepts {v:?}");
        }
        for v in bad {
            assert!(!kind.check(v), "{kind:?} refuses {v:?}");
        }
    }
}

#[test]
fn a_refused_value_names_the_shape_it_must_have() {
    for (kind, want) in [
        (ValueKind::Numeric, "number"),
        (ValueKind::Label, "lowercase letters"),
        (ValueKind::Segment, "ID ("),
        (ValueKind::Text, "valid value"),
    ] {
        match kind.checked("field", "") {
            Err(Error::Invalid(m)) => assert!(m.contains(want), "{kind:?}: {m}"),
            other => panic!("{kind:?}: {other:?}"),
        }
    }
}

#[test]
fn names_start_with_a_lowercase_letter() {
    for good in ["a", "shop_id", "a1", &"a".repeat(64)] {
        assert!(is_name(good), "{good}");
    }
    for bad in ["", "1abc", "_x", "Abc", "a-b", "a.b", &"a".repeat(65)] {
        assert!(!is_name(bad), "{bad}");
    }
}

#[test]
fn a_brace_in_a_label_or_segment_is_a_placeholder_that_does_not_fill_it() {
    for bad in [
        "{shop.example.com",
        "shop}.example.com",
        "{Shop}.example.com",
    ] {
        let e = HostPattern::parse(bad).expect_err(bad);
        assert!(e.contains("placeholder"), "{bad}: {e}");
    }
    for bad in ["/x/{id", "/x/id}"] {
        let e = PathTemplate::parse(bad).expect_err(bad);
        assert!(e.contains("placeholder"), "{bad}: {e}");
    }
}

#[test]
fn literal_path_segments_are_never_empty_or_dot_segments() {
    assert!(PathTemplate::parse("/ex/jira/{cloud_id}/v1.2").is_ok());
    for bad in [
        "/a//b",
        "/a/./b",
        "/a/../b",
        "/a/%2e%2E/b",
        "/a/%2E/b",
        "/a/x%2ex/b",
        "/a b",
        "x/y",
    ] {
        assert!(PathTemplate::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_url_template_keeps_its_literal_query_and_refuses_any_brace_in_it() {
    let t = UrlTemplate::parse("https://auth.example.com/authorize?owner=user").unwrap();
    assert_eq!(t.query(), Some("owner=user"));
    assert_eq!(
        UrlTemplate::parse("https://auth.example.com/authorize")
            .unwrap()
            .query(),
        None
    );
    for bad in [
        "https://api.example.com/x?a={",
        "https://api.example.com/x?a=}",
    ] {
        assert!(UrlTemplate::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn caller_paths_start_with_a_slash_and_hold_no_backslash_fragment_or_dot_segment() {
    for good in ["/", "/v1/users/me", "/a.b/c?x=..", "/a?b=%5c"] {
        assert!(check_caller_path(good).is_ok(), "{good}");
    }
    for bad in [
        "v1/users",
        "",
        "/a\\b",
        "/a#b",
        "/a%5Cb",
        "/a/../b",
        "/a/%2e%2e/b",
        "/./a",
    ] {
        assert!(check_caller_path(bad).is_err(), "{bad}");
    }
}

// =====================================================================
// Identify
// =====================================================================

#[tokio::test]
async fn identify_reads_the_account_through_json_pointers() {
    let net = FakeNet::new(|_| {
        reply(
            200,
            r#"{"bot":{"owner":{"user":{"id":"u-1"}},"workspace_name":"Acme","workspace_id":"w-9"}}"#,
        )
    });
    let spec = spec(NOTION, &oauth_secrets());
    let (credential, cfg) = (token("tok", None), config(&[]));
    let up = SpecUpstream {
        spec: &spec,
        credential: &credential,
        config: &cfg,
        http: &net,
    };
    let id = spec.identify.identify(&up, &cfg).await.expect("identify");
    assert_eq!(id.account.id.0, "u-1");
    assert_eq!(id.account.label, "Acme");
    assert_eq!(id.config, config(&[("workspace_id", "w-9")]));
    let sent = &net.seen()[0];
    assert_eq!(
        (sent.method.as_str(), sent.url.as_str()),
        ("GET", "https://api.notion.com/v1/users/me")
    );
    assert_eq!(sent.header("authorization"), "Bearer tok");
    assert_eq!(sent.header("notion-version"), "2022-06-28");
}

#[tokio::test]
async fn identify_refuses_a_credential_the_provider_rejects_or_an_answer_without_an_account() {
    let spec = spec(NOTION, &oauth_secrets());
    let (credential, cfg) = (token("typo", None), config(&[]));
    for (status, body) in [(401, "{}"), (200, r#"{"bot":{}}"#), (200, "not json")] {
        let net = FakeNet::new(move |_| reply(status, body));
        let up = SpecUpstream {
            spec: &spec,
            credential: &credential,
            config: &cfg,
            http: &net,
        };
        assert!(
            matches!(
                spec.identify.identify(&up, &cfg).await.err(),
                Some(Error::Invalid(_))
            ),
            "{status} {body}"
        );
    }
}

#[tokio::test]
async fn identify_treats_an_answer_outside_2xx_as_unavailable() {
    let spec = spec(NOTION, &oauth_secrets());
    let (credential, cfg) = (token("tok", None), config(&[]));
    let account =
        r#"{"bot":{"owner":{"user":{"id":"u-1"}},"workspace_name":"Acme","workspace_id":"w-9"}}"#;
    for status in [302, 404, 500] {
        let net = FakeNet::new(move |_| reply(status, account));
        let up = SpecUpstream {
            spec: &spec,
            credential: &credential,
            config: &cfg,
            http: &net,
        };
        assert!(
            matches!(
                spec.identify.identify(&up, &cfg).await.err(),
                Some(Error::Unavailable)
            ),
            "{status}"
        );
    }
}

#[tokio::test]
async fn a_linear_style_identify_hook_posts_a_graphql_query() {
    let def = r#"
id: linear
name: Linear
connect:
  kind: oauth2_code
  authorize_url: https://linear.app/oauth/authorize
  token_url: https://api.linear.app/oauth/token
  revoke_url: https://api.linear.app/oauth/revoke
  scopes: [read, write]
api: { base_url: https://api.linear.app, auth: { kind: bearer } }
identify: { request: GET /unused, account_id: /x, label: /x }
hooks: { identify: linear_viewer, connect: comma_scopes, revoker: bearer_revoke }
"#;
    let net = FakeNet::new(|r| match r.url.as_str() {
        "https://api.linear.app/graphql" => {
            reply(200, r#"{"data":{"viewer":{"id":"v1","email":"a@b.c"}}}"#)
        }
        _ => reply(200, "{}"),
    });
    let spec = spec(def, &oauth_secrets());
    let (credential, cfg) = (token("lin", None), config(&[]));
    let up = SpecUpstream {
        spec: &spec,
        credential: &credential,
        config: &cfg,
        http: &net,
    };
    let id = spec.identify.identify(&up, &cfg).await.expect("identify");
    assert_eq!(
        (id.account.id.0.as_str(), id.account.label.as_str()),
        ("v1", "a@b.c")
    );
    let sent = &net.seen()[0];
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.json()["query"], "{ viewer { id email } }");

    let c = Ctx::new();
    let (url, _) = redirect_of(&spec, &c.with(&net)).await;
    assert_eq!(query(&url)["scope"], "read,write", "comma_scopes");

    spec.revoker
        .as_ref()
        .expect("a revoker")
        .revoke(&credential, &cfg, &net)
        .await
        .expect("revoked");
    let sent = net.seen().pop().expect("sent");
    assert_eq!(
        (sent.method.as_str(), sent.url.as_str()),
        ("POST", "https://api.linear.app/oauth/revoke")
    );
    assert_eq!(sent.header("authorization"), "Bearer lin");
    assert!(sent.body.is_empty());
}

// =====================================================================
// Classify
// =====================================================================

fn head(status: u16, headers: &[(&str, &str)]) -> http::response::Parts {
    let mut b = http::Response::builder().status(status);
    for (k, v) in headers {
        b = b.header(*k, *v);
    }
    b.body(()).expect("response").into_parts().0
}

#[test]
fn the_standard_classifier_reads_status_and_www_authenticate() {
    let www = "www-authenticate";
    assert_eq!(standard_verdict(&head(200, &[])), Verdict::Fine);
    assert_eq!(standard_verdict(&head(401, &[])), Verdict::Expired);
    assert_eq!(
        standard_verdict(&head(401, &[(www, r#"Bearer error="invalid_token""#)])),
        Verdict::Expired
    );
    assert_eq!(
        standard_verdict(&head(
            403,
            &[(
                www,
                r#"Bearer realm="x", error="insufficient_scope", scope="files:read files:write""#
            )]
        )),
        Verdict::MissingScope(vec![
            Scope("files:read".into()),
            Scope("files:write".into())
        ])
    );
    assert_eq!(
        standard_verdict(&head(403, &[])),
        Verdict::Fine,
        "no access to a resource is the provider's answer"
    );
    assert_eq!(
        standard_verdict(&head(429, &[("retry-after", "30")])),
        Verdict::RateLimited {
            retry_after_secs: 30
        }
    );
    assert_eq!(
        standard_verdict(&head(429, &[])),
        Verdict::RateLimited {
            retry_after_secs: 60
        }
    );
    assert_eq!(standard_verdict(&head(500, &[])), Verdict::Fine);
}

#[test]
fn www_authenticate_with_several_challenges_and_escapes_parses() {
    let h = head(
        401,
        &[(
            "www-authenticate",
            r#"Basic realm="a, b", Bearer error="invalid_token", error_description="say \"hi\"""#,
        )],
    );
    let c = bearer(&h.headers).expect("a bearer challenge");
    assert_eq!(c.param("error"), Some("invalid_token"));
    assert_eq!(c.param("error_description"), Some(r#"say "hi""#));
    for junk in [
        "",
        "Bearer",
        "Bearer error=\"unterminated",
        "=,=",
        "Negotiate abc==",
        "\\",
    ] {
        // Never panics or loops; junk is no expiry or scope signal.
        let h = head(401, &[("www-authenticate", junk)]);
        assert_eq!(standard_verdict(&h), Verdict::Expired, "{junk:?}");
    }
}

#[test]
fn a_slack_style_hook_reads_ok_false_and_falls_back_to_the_standard() {
    let spec = spec(SLACK, &oauth_secrets());
    let ok = head(200, &[("content-type", "application/json")]);
    assert_eq!(spec.classify.peek(&ok), 4 * 1024);
    let c = |h: &http::response::Parts, b: &str| spec.classify.classify(h, b.as_bytes());
    assert_eq!(
        c(&ok, r#"{"ok":false,"error":"invalid_auth"}"#),
        Verdict::Revoked
    );
    assert_eq!(
        c(&ok, r#"{"ok":false,"error":"token_expired"}"#),
        Verdict::Expired
    );
    assert_eq!(
        c(
            &ok,
            r#"{"ok":false,"error":"missing_scope","needed":"chat:write,channels:read"}"#
        ),
        Verdict::MissingScope(vec![
            Scope("chat:write".into()),
            Scope("channels:read".into())
        ])
    );
    assert_eq!(
        c(&ok, r#"{"ok":false,"error":"channel_not_found"}"#),
        Verdict::Fine
    );
    assert_eq!(c(&ok, r#"{"ok":true}"#), Verdict::Fine);
    assert_eq!(
        c(&head(401, &[]), ""),
        Verdict::Expired,
        "the standard part still runs first"
    );

    // Without the hook, Slack's auth errors would look fine.
    let plain = SLACK.replace("hooks: { classify: slack_ok_false }", "");
    let spec = super::test::spec(&plain, &oauth_secrets());
    assert_eq!(
        spec.classify
            .classify(&ok, br#"{"ok":false,"error":"invalid_auth"}"#),
        Verdict::Fine
    );
}

#[test]
fn a_google_403_rate_limit_is_rate_limited_not_a_permission() {
    let spec = spec(GOOGLE, &oauth_secrets());
    let h = head(403, &[("content-type", "application/json")]);
    assert!(spec.classify.peek(&h) > 0);
    let limited = r#"{"error":{"code":403,"errors":[{"domain":"usageLimits","reason":"rateLimitExceeded"}]}}"#;
    assert_eq!(
        spec.classify.classify(&h, limited.as_bytes()),
        Verdict::RateLimited {
            retry_after_secs: 60
        }
    );
    let denied = r#"{"error":{"code":403,"errors":[{"reason":"forbidden"}]}}"#;
    assert_eq!(spec.classify.classify(&h, denied.as_bytes()), Verdict::Fine);
    assert_eq!(
        spec.classify.classify(&head(401, &[]), b""),
        Verdict::Expired
    );
}

// =====================================================================
// Refresh and revoke
// =====================================================================

#[tokio::test]
async fn a_refresh_token_refresh_keeps_an_unrotated_token_and_reads_nested_tokens() {
    let net = FakeNet::new(|_| {
        reply(
            200,
            r#"{"ok":true,"authed_user":{"access_token":"xoxp-2","expires_in":43200}}"#,
        )
    });
    let spec = spec(SLACK, &oauth_secrets());
    let Ok(Refreshed::Fresh(c)) = spec
        .refresher
        .as_ref()
        .expect("a refresher")
        .refresh(&token("xoxp-1", Some("xoxe-r")), &config(&[]), &net)
        .await
    else {
        panic!("fresh")
    };
    let Credential::Token {
        access,
        refresh,
        expires_at,
    } = c
    else {
        panic!("a token")
    };
    assert_eq!(
        (access.0.as_str(), refresh.map(|r| r.0), expires_at),
        ("xoxp-2", Some("xoxe-r".to_owned()), Some(NOW + 43200))
    );
    let f = net.seen()[0].form();
    assert_eq!(
        (f["grant_type"].as_str(), f["refresh_token"].as_str()),
        ("refresh_token", "xoxe-r")
    );
}

#[tokio::test]
async fn a_refresh_uses_the_client_that_issued_the_grant() {
    let net = FakeNet::new(|_| reply(200, r#"{"access_token":"new"}"#));
    let spec = spec(NOTION, &oauth_secrets());
    let refresher = spec.refresher.as_ref().expect("a refresher");
    // Issued by the retired client (client auth in the body).
    let cfg = config(&[(ISSUING_CLIENT_KEY, "old-cid")]);
    let r = refresher.refresh(&token("a", Some("r")), &cfg, &net).await;
    assert!(matches!(r, Ok(Refreshed::Fresh(_))));
    let sent = net.seen();
    let f = sent[0].form();
    assert_eq!(f["client_id"], "old-cid");
    assert_eq!(f["client_secret"], "old-secret");
    assert_eq!(sent[0].header("authorization"), "", "one auth method");
    // No issuing client: the current one.
    let r = refresher
        .refresh(&token("a", Some("r")), &config(&[]), &net)
        .await;
    assert!(matches!(r, Ok(Refreshed::Fresh(_))));
    assert_eq!(
        net.seen()[1].header("authorization"),
        format!("Basic {}", STANDARD.encode("cid:csecret"))
    );
    // A client the secrets no longer hold: Macro's problem, not the user's.
    let cfg = config(&[(ISSUING_CLIENT_KEY, "gone")]);
    let r = refresher.refresh(&token("a", Some("r")), &cfg, &net).await;
    assert!(matches!(r, Err(Error::Unavailable)));
    assert_eq!(net.seen().len(), 2, "nothing sent with another's secret");
}

fn plain_refresher() -> RefreshToken {
    RefreshToken {
        provider: ProviderId("plain".into()),
        endpoint: TokenEndpoint {
            url: UrlTemplate::parse("https://auth.example.com/token").expect("url"),
            style: TokenStyle::Form,
            token_path: vec![],
        },
        clients: ClientSet {
            current: client("cid", "cs", ClientAuth::Post),
            retired: vec![],
        },
        clock: clock(),
    }
}

#[tokio::test]
async fn only_invalid_grant_means_revoked() {
    let refresh = |net: FakeNet| async move {
        plain_refresher()
            .refresh(&token("a", Some("r")), &config(&[]), &net)
            .await
    };
    let revoked = refresh(FakeNet::new(|_| reply(400, r#"{"error":"invalid_grant"}"#))).await;
    assert!(matches!(revoked, Ok(Refreshed::Revoked)));
    let ours = refresh(FakeNet::new(|_| {
        reply(401, r#"{"error":"invalid_client"}"#)
    }))
    .await;
    assert!(
        matches!(ours, Err(Error::Unavailable)),
        "Macro's broken client secret is not every user's revocation"
    );
    let unauthorized = refresh(FakeNet::new(|_| {
        reply(400, r#"{"error":"unauthorized_client"}"#)
    }))
    .await;
    assert!(matches!(unauthorized, Err(Error::Unavailable)));
    let down = refresh(FakeNet::new(|_| reply(503, ""))).await;
    assert!(matches!(down, Err(Error::Unavailable)));
    let r = plain_refresher()
        .refresh(&token("a", None), &config(&[]), &FakeNet::offline())
        .await;
    assert!(
        matches!(r, Ok(Refreshed::Revoked)),
        "nothing to refresh with"
    );
}

#[tokio::test]
async fn the_rfc_7009_revoker_revokes_the_refresh_token() {
    let net = FakeNet::new(|_| reply(200, ""));
    let spec = spec(NOTION, &oauth_secrets());
    spec.revoker
        .as_ref()
        .expect("a revoker")
        .revoke(&token("a", Some("r")), &config(&[]), &net)
        .await
        .expect("revoked");
    let sent = &net.seen()[0];
    assert_eq!(sent.url, "https://api.notion.com/v1/oauth/revoke");
    assert_eq!(
        sent.form(),
        BTreeMap::from([
            ("token".into(), "r".into()),
            ("token_type_hint".into(), "refresh_token".into())
        ])
    );
    assert!(sent.header("authorization").starts_with("Basic "));

    let r = Rfc7009 {
        endpoint: TokenEndpoint {
            url: UrlTemplate::parse("https://auth.example.com/revoke").expect("url"),
            style: TokenStyle::Form,
            token_path: vec![],
        },
        clients: ClientSet {
            current: client("cid", "cs", ClientAuth::Basic),
            retired: vec![],
        },
    };
    let res = r
        .revoke(
            &token("a", None),
            &config(&[]),
            &FakeNet::new(|_| reply(503, "")),
        )
        .await;
    assert!(matches!(res, Err(Error::Unavailable)));
}

#[tokio::test]
async fn notion_style_hooks_send_json_token_requests_and_revocations() {
    let def = NOTION.replace(
        "identify:\n",
        "hooks: { token_request: json_basic_token, revoker: json_basic_revoke }\nidentify:\n",
    );
    let net = FakeNet::new(|_| reply(200, r#"{"access_token":"n2","refresh_token":"nr2"}"#));
    let spec = spec(&def, &oauth_secrets());
    let r = spec
        .refresher
        .as_ref()
        .expect("a refresher")
        .refresh(&token("n1", Some("nr1")), &config(&[]), &net)
        .await;
    assert!(matches!(r, Ok(Refreshed::Fresh(_))));
    spec.revoker
        .as_ref()
        .expect("a revoker")
        .revoke(&token("n2", Some("nr2")), &config(&[]), &net)
        .await
        .expect("revoked");
    let sent = net.seen();
    assert_eq!(sent[0].header("content-type"), "application/json");
    assert_eq!(
        sent[0].json(),
        serde_json::json!({ "grant_type": "refresh_token", "refresh_token": "nr1" })
    );
    assert_eq!(
        sent[0].header("authorization"),
        format!("Basic {}", STANDARD.encode("cid:csecret"))
    );
    assert_eq!(sent[1].url, "https://api.notion.com/v1/oauth/revoke");
    assert_eq!(sent[1].json(), serde_json::json!({ "token": "n2" }));
}

#[tokio::test]
async fn revoke_never_sends_nothing() {
    let def = GOOGLE.replace(
        "hooks: { classify: google_rate_limit }",
        "hooks: { classify: google_rate_limit, revoker: revoke_never }",
    );
    let spec = spec(&def, &oauth_secrets());
    spec.revoker
        .as_ref()
        .expect("a revoker")
        .revoke(&token("a", Some("r")), &config(&[]), &FakeNet::offline())
        .await
        .expect("done");
}

// =====================================================================
// GitHub App
// =====================================================================

fn github_secrets() -> ProviderSecrets {
    ProviderSecrets {
        clients: Some(ClientSet {
            current: client("Iv1.abc", "gh-cs", ClientAuth::Post),
            retired: vec![],
        }),
        keys: BTreeMap::from([
            ("app_id".into(), Secret("12345".into())),
            ("private_key".into(), Secret(test_app_pem())),
        ]),
    }
}

/// GitHub: user sign-in, the user's installations (42 and 7), installation tokens.
fn github_net() -> FakeNet {
    FakeNet::new(|r| match r.url.as_str() {
        "https://github.com/login/oauth/access_token" => {
            assert_eq!(r.form()["client_id"], "Iv1.abc");
            reply(200, r#"{"access_token":"ghu_user"}"#)
        }
        "https://api.github.com/user/installations?per_page=100" => {
            assert_eq!(r.header("authorization"), "Bearer ghu_user");
            reply(
                200,
                r#"{"total_count":2,"installations":[{"id":7},{"id":42}]}"#,
            )
        }
        "https://api.github.com/app/installations/42/access_tokens" => reply(
            201,
            r#"{"token":"ghs_inst","expires_at":"2027-01-15T08:00:00Z"}"#,
        ),
        other => panic!("unexpected {other}"),
    })
}

#[tokio::test]
async fn a_github_app_install_checks_the_user_can_reach_it_then_mints_a_token() {
    use rsa::signature::Verifier;

    let net = github_net();
    let spec = spec(GITHUB_APP, &github_secrets());
    let c = Ctx::new();
    let ctx = c.with(&net);
    let (url, st) = redirect_of(&spec, &ctx).await;
    assert_eq!(url.path(), "/apps/macro/installations/new");
    let state = query(&url)["state"].clone();
    let cb = callback(&[
        ("state", &state),
        ("installation_id", "42"),
        ("code", "c"),
        ("setup_action", "install"),
    ]);
    let Ok(Advance::Done(grant)) = spec.connect.advance(&ctx, st, cb).await else {
        panic!("done")
    };
    let Credential::Token {
        access,
        refresh,
        expires_at,
    } = grant.credential
    else {
        panic!("a token")
    };
    assert_eq!(access.0, "ghs_inst");
    assert!(refresh.is_none(), "no user secret is kept");
    assert_eq!(expires_at, parse_utc("2027-01-15T08:00:00Z"));
    assert_eq!(grant.config, config(&[("installation_id", "42")]));

    // The mint was authorized by an RS256 JWT from the app key.
    let mint = net
        .seen()
        .into_iter()
        .find(|s| s.url.ends_with("/access_tokens"))
        .expect("a mint");
    let jwt = mint
        .header("authorization")
        .strip_prefix("Bearer ")
        .expect("bearer")
        .to_owned();
    let parts: Vec<&str> = jwt.split('.').collect();
    let claims: serde_json::Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).expect("b64")).expect("json");
    assert_eq!(claims["iss"], "12345");
    let (iat, exp) = (
        claims["iat"].as_u64().expect("iat"),
        claims["exp"].as_u64().expect("exp"),
    );
    assert!(exp - iat <= 600 && iat <= NOW && exp > NOW);
    let public = test_app_key().to_public_key();
    let sig =
        rsa::pkcs1v15::Signature::try_from(&URL_SAFE_NO_PAD.decode(parts[2]).expect("b64")[..])
            .expect("signature");
    rsa::pkcs1v15::VerifyingKey::<Sha256>::new(public)
        .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig)
        .expect("signed by the app key");
    assert!(
        !mint.header("user-agent").is_empty(),
        "GitHub requires a User-Agent"
    );

    // Refreshing is minting again.
    let r = spec
        .refresher
        .as_ref()
        .expect("a refresher")
        .refresh(&token("old", None), &grant.config, &github_net())
        .await;
    assert!(
        matches!(r, Ok(Refreshed::Fresh(Credential::Token { access, .. })) if access.0 == "ghs_inst")
    );
}

#[tokio::test]
async fn an_installation_id_edited_into_the_callback_is_refused() {
    let net = github_net();
    let spec = spec(GITHUB_APP, &github_secrets());
    let c = Ctx::new();
    let ctx = c.with(&net);
    let (url, st) = redirect_of(&spec, &ctx).await;
    let state = query(&url)["state"].clone();
    for (id, code) in [("999", Some("c")), ("42", None), ("42/../1", Some("c"))] {
        let mut q = vec![("state", state.as_str()), ("installation_id", id)];
        q.extend(code.map(|c| ("code", c)));
        let res = spec.connect.advance(&ctx, st.clone(), callback(&q)).await;
        assert!(
            matches!(res.err(), Some(Error::Invalid(_))),
            "{id} {code:?}"
        );
    }
    assert!(
        !net.seen().iter().any(|s| s.url.ends_with("/access_tokens")),
        "nothing was minted"
    );
}

// =====================================================================
// Forms
// =====================================================================

#[tokio::test]
async fn forms_make_keys_and_client_credentials() {
    let sendgrid = r#"
id: sendgrid
name: SendGrid
connect:
  kind: form
  credential: key
  fields: [{ name: api_key, label: API key, secret: true }]
api: { base_url: https://api.sendgrid.com, auth: { kind: bearer } }
identify: { request: GET /v3/user/profile, account_id: /username, label: /username }
"#;
    let spec = spec(sendgrid, &ProviderSecrets::default());
    let net = FakeNet::offline();
    let c = Ctx::new();
    let ctx = c.with(&net);
    let (Step::Form(f), st) = start(&spec, &ctx).await else {
        panic!("a form")
    };
    assert!(f[0].secret);
    let Ok(Advance::Done(grant)) = spec
        .connect
        .advance(&ctx, st, form(&[("api_key", " SG.key ")]))
        .await
    else {
        panic!("done")
    };
    assert!(
        matches!(&grant.credential, Credential::Key(k) if k.0 == " SG.key "),
        "secrets are kept exactly as typed"
    );
    assert!(grant.config.0.is_empty());
    assert!(spec.refresher.is_none(), "keys don't expire");

    let zendesk = r#"
id: zendesk-cc
name: Zendesk
connect:
  kind: form
  credential:
    client_credentials: { token_url: "https://{subdomain}.zendesk.com/oauth/tokens" }
  fields:
    - { name: subdomain, label: Subdomain, config: true }
    - { name: client_id, label: Client ID }
    - { name: client_secret, label: Client secret, secret: true }
api: { base_url: "https://{subdomain}.zendesk.com/api/v2", auth: { kind: bearer } }
identify: { request: GET /users/me.json, account_id: /user/id, label: /user/name }
"#;
    let spec = super::test::spec(zendesk, &ProviderSecrets::default());
    let net = FakeNet::new(|r| {
        assert_eq!(r.url, "https://acme.zendesk.com/oauth/tokens");
        assert_eq!(
            r.header("authorization"),
            format!("Basic {}", STANDARD.encode("zcid:zcs"))
        );
        assert_eq!(r.form()["grant_type"], "client_credentials");
        reply(200, r#"{"access_token":"zat","expires_in":600}"#)
    });
    let ctx = c.with(&net);
    let (_, st) = start(&spec, &ctx).await;
    let input = form(&[
        ("subdomain", "Acme"),
        ("client_id", "zcid"),
        ("client_secret", "zcs"),
    ]);
    let Ok(Advance::Done(grant)) = spec.connect.advance(&ctx, st, input).await else {
        panic!("done")
    };
    assert_eq!(grant.config, config(&[("subdomain", "acme")]));
    assert!(matches!(
        &grant.credential,
        Credential::ClientCredentials { client_id, client_secret, token: Some((t, at)) }
            if client_id == "zcid" && client_secret.0 == "zcs" && t.0 == "zat" && *at == NOW + 600
    ));
    // The refresher runs the same grant again.
    let r = spec
        .refresher
        .as_ref()
        .expect("a refresher")
        .refresh(&grant.credential, &grant.config, &net)
        .await;
    assert!(matches!(r, Ok(Refreshed::Fresh(_))));
}

#[tokio::test]
async fn a_field_pattern_refuses_values_outside_it() {
    let def = SHOPIFY.replace(
        "{ name: shop, label: Shop name, config: true }",
        "{ name: shop, label: Shop name, config: true, pattern: \"^[a-z]+$\" }",
    );
    let spec = spec(&def, &oauth_secrets());
    let net = FakeNet::offline();
    let c = Ctx::new();
    let ctx = c.with(&net);
    let (_, st) = start(&spec, &ctx).await;
    let res = spec
        .connect
        .advance(&ctx, st, form(&[("shop", "shop-1")]))
        .await;
    assert!(
        matches!(res, Ok(Advance::Show(Step::Form(_), _))),
        "a label, but not the pattern"
    );
    let (_, st) = start(&spec, &ctx).await;
    let res = spec
        .connect
        .advance(&ctx, st, form(&[("shop", "shop")]))
        .await;
    assert!(matches!(res, Ok(Advance::Show(Step::Redirect(_), _))));
}

// =====================================================================
// Signers
// =====================================================================

#[test]
fn the_query_signer_replaces_a_callers_key_and_keeps_the_rest() {
    let mut req = http::Request::get("https://api.example.com/v1/x?q=a%20b&api_key=stolen&n=1")
        .body(Bytes::new())
        .expect("request");
    QuerySigner {
        name: "api_key".into(),
    }
    .sign(
        &Credential::Key(Secret("k&1".into())),
        &config(&[]),
        &mut req,
    )
    .expect("signs");
    assert_eq!(
        req.uri().to_string(),
        "https://api.example.com/v1/x?q=a%20b&n=1&api_key=k%261"
    );
}

#[test]
fn sigv4_matches_the_aws_documented_example() {
    let at = u64::try_from(days_from_civil(2015, 8, 30) * 86_400).expect("positive")
        + 12 * 3600
        + 36 * 60;
    let signer = Sigv4Signer {
        service: "iam".into(),
        clock: Arc::new(At(at)),
    };
    let mut req =
        http::Request::get("https://iam.amazonaws.com/?Action=ListUsers&Version=2010-05-08")
            .header(
                "content-type",
                "application/x-www-form-urlencoded; charset=utf-8",
            )
            .body(Bytes::new())
            .expect("request");
    let c = Credential::SigningSecret {
        key_id: "AKIDEXAMPLE".into(),
        secret: Secret("wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into()),
    };
    signer
        .sign(&c, &config(&[("region", "us-east-1")]), &mut req)
        .expect("signs");
    assert_eq!(req.headers()["x-amz-date"], "20150830T123600Z");
    assert_eq!(
        req.headers()["authorization"],
        "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/iam/aws4_request, \
         SignedHeaders=content-type;host;x-amz-date, \
         Signature=5d672d79c15b13162d9279b0855cfba6789a8edb4c82c400e06b5924a6f2b5d7"
    );
    // RFC 4231 test case 2.
    assert_eq!(
        hex(&hmac(b"Jefe", b"what do ya want for nothing?").expect("hmac")),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    assert!(
        signer
            .sign(&c, &config(&[("region", "us-east-1.evil")]), &mut req)
            .is_err()
    );
}

// =====================================================================
// Validation
// =====================================================================

#[test]
fn a_definition_with_mistakes_fails_with_every_problem_listed() {
    let def = r#"
id: acme
name: Acme
connect:
  kind: oauth2_code
  authorize_url: "https://{tenant}.acme.com/authorize"
  token_url: "https://{tenant}.acme.com/token"
  params: { state: fixed }
  scopes: ["read write"]
  ask_first: [{ name: tenant, label: Tenant }]
api:
  base_url: "https://{region}.api.acme.com"
  allowed_hosts: ["https://other.acme.com", "10.0.0.1"]
  auth: { kind: header, name: X-Key, template: "{key}" }
  headers: { Authorization: Basic abc }
identify: { request: FETCH me, account_id: id, label: /name }
hooks: { classify: acme_magic, colour: blue }
"#;
    let no_secret = ProviderSecrets {
        clients: Some(ClientSet {
            current: OAuthClient {
                id: ClientId("x".into()),
                secret: None,
                auth: ClientAuth::Basic,
            },
            retired: vec![],
        }),
        keys: BTreeMap::new(),
    };
    let errs = errors(def, &no_secret);
    for (at, problem) in [
        ("hooks.classify", "no classify hook named `acme_magic`"),
        ("hooks.colour", "unknown part"),
        ("api.base_url", "nothing provides `{region}`"),
        ("api.allowed_hosts[0]", "not a lowercase host name"),
        ("api.allowed_hosts[1]", "not a lowercase host name"),
        ("connect.token_url", "nothing provides `{tenant}`"),
        ("secrets.clients", "needs an ID and a secret"),
        ("connect.params.state", "set by the service"),
        (
            "connect.scopes[0]",
            "a scope may not be empty or contain spaces",
        ),
        (
            "api.auth.template",
            "must contain {token} and no other placeholder",
        ),
        (
            "api.headers.Authorization",
            "a fixed header may not set this",
        ),
        ("identify.request", "must be `GET /path` or `POST /path`"),
        ("identify.account_id", "a JSON pointer starts with /"),
    ] {
        assert!(
            errs.iter()
                .any(|e| e.at == at && e.problem.contains(problem)),
            "expected {at}: {problem}\ngot: {errs:#?}"
        );
    }
}

#[test]
fn unknown_fields_are_refused_so_typos_cannot_switch_things_off() {
    let typo = SHOPIFY.replace("pkce: true", "pcke: true");
    let err = serde_yaml::from_str::<ProviderDef>(&typo).err();
    assert!(
        err.is_some_and(|e| e.to_string().contains("pcke")),
        "the format refuses it"
    );
}

#[test]
fn signers_and_credentials_must_fit_and_secrets_must_parse() {
    let def = r#"
id: aws-ish
name: X
connect:
  kind: form
  credential: key
  fields: [{ name: k, label: Key, secret: true }]
api: { base_url: https://api.example.com, auth: { kind: sigv4, service: s3 } }
identify: { request: GET /, account_id: /id, label: /id }
"#;
    let errs = errors(def, &ProviderSecrets::default());
    assert!(
        has(&errs, "api.auth", "cannot sign the Key credential"),
        "{errs:#?}"
    );
    assert!(has(&errs, "api.auth", "region"), "{errs:#?}");

    let mut s = github_secrets();
    s.keys
        .insert("private_key".into(), Secret("not a key".into()));
    assert!(has(
        &errors(GITHUB_APP, &s),
        "secrets.private_key",
        "not an RSA private key"
    ));
    let mut s = github_secrets();
    s.keys.remove("app_id");
    assert!(has(&errors(GITHUB_APP, &s), "secrets.app_id", "missing"));
}

#[test]
fn mcp_oauth_definitions_are_not_built_here() {
    let def = r#"
id: some-mcp
name: M
connect: { kind: mcp_oauth }
api: { base_url: https://mcp.example.com, mcp_endpoint: /mcp, auth: { kind: bearer } }
identify: { request: POST /, account_id: /id, label: /id }
"#;
    assert!(has(
        &errors(def, &ProviderSecrets::default()),
        "connect",
        "mcp_oauth"
    ));
}

#[test]
fn a_connect_hook_declares_the_config_it_saves() {
    // Atlassian: after consent, pick a site; its cloud_id fills the base path.
    let jira = r#"
id: jira
name: Jira
connect:
  kind: oauth2_code
  authorize_url: https://auth.atlassian.com/authorize
  token_url: https://auth.atlassian.com/oauth/token
  params: { audience: api.atlassian.com }
api: { base_url: "https://api.atlassian.com/ex/jira/{cloud_id}", auth: { kind: bearer } }
identify: { request: GET /rest/api/3/myself, account_id: /accountId, label: /displayName }
hooks: { connect: atlassian_site_picker, token_request: json_post_token }
"#;
    let mut hooks = Hooks::builtin();
    let picker = |provides: &[&str]| {
        Hook::<dyn ConnectMethod>::new(|i| i.standard.ok_or_else(|| "no standard".to_owned()))
            .provides(provides)
    };
    hooks
        .connect
        .insert("atlassian_site_picker".into(), picker(&[]));
    let errs = build_with(jira, &oauth_secrets(), &hooks)
        .err()
        .expect("problems");
    assert!(
        has(&errs, "api.base_url", "nothing provides `{cloud_id}`"),
        "{errs:#?}"
    );
    hooks
        .connect
        .insert("atlassian_site_picker".into(), picker(&["cloud_id"]));
    let spec = build_with(jira, &oauth_secrets(), &hooks).expect("builds");
    let url = spec
        .endpoints
        .resolve(
            &config(&[("cloud_id", "1a2b-3c")]),
            &uri("/rest/api/3/myself"),
        )
        .expect("resolves");
    assert_eq!(
        url.as_str(),
        "https://api.atlassian.com/ex/jira/1a2b-3c/rest/api/3/myself"
    );
}

#[test]
fn a_hook_declares_the_provider_secrets_it_reads() {
    let mut hooks = Hooks::builtin();
    hooks.classify.insert(
        "keyed".into(),
        Hook::new(|i| i.standard.ok_or_else(|| "no standard".to_owned()))
            .needs_keys(&["signing_key"]),
    );
    let def = NOTION.replace("identify:\n", "hooks: { classify: keyed }\nidentify:\n");
    let errs = build_with(&def, &oauth_secrets(), &hooks)
        .err()
        .expect("problems");
    assert!(has(&errs, "secrets.signing_key", "missing"), "{errs:#?}");
}

// =====================================================================
// The catalog
// =====================================================================

fn catalog(defs: &[&str], secrets: &[(&str, ProviderSecrets)]) -> DefinitionCatalog {
    DefinitionCatalog::new(
        defs.iter().map(|d| parse(d)).collect(),
        CatalogEnv {
            secrets: Arc::new(StaticSecrets(
                secrets
                    .iter()
                    .map(|(id, s)| ((*id).to_owned(), s.clone()))
                    .collect(),
            )),
            clients: Arc::new(NoClients),
            clock: clock(),
            public_origin: Url::parse("https://connect.example.com").expect("url"),
        },
    )
}

#[tokio::test]
async fn the_catalog_checks_every_definition_and_builds_on_use() {
    let good = catalog(
        &[NOTION, SLACK],
        &[("notion", oauth_secrets()), ("slack", oauth_secrets())],
    );
    assert_eq!(good.check().await, Ok(()));
    assert_eq!(good.list().await.map(|l| l.len()), Ok(2));
    let notion = good
        .get(&ProviderId("notion".into()), &config(&[]))
        .await
        .expect("notion");
    assert_eq!(notion.info.name, "Notion");
    let (id, _) = good
        .for_target(&ConnectTarget::Provider(ProviderId("slack".into())))
        .await
        .expect("slack");
    assert_eq!(id.0, "slack");
    assert!(matches!(
        good.get(&ProviderId("nope".into()), &config(&[]))
            .await
            .err(),
        Some(Error::NotFound)
    ));

    let some = catalog(&[NOTION, SLACK], &[("slack", oauth_secrets())]);
    match some.check().await {
        Err(Error::Invalid(problems)) => {
            assert!(
                problems
                    .lines()
                    .any(|l| l.starts_with("notion: secrets.clients")),
                "{problems}"
            );
            assert!(!problems.contains("slack"), "{problems}");
        }
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[tokio::test]
async fn an_alias_inherits_its_parents_sections_app_and_secrets() {
    let alias = r#"
id: gmail
name: Gmail
alias: google
api: { base_url: https://gmail.googleapis.com/gmail/v1, auth: { kind: bearer } }
"#;
    // Secrets only under the parent's ID.
    let cat = catalog(&[GOOGLE, alias], &[("google", oauth_secrets())]);
    assert_eq!(cat.check().await, Ok(()));
    let (id, spec) = cat
        .for_target(&ConnectTarget::Provider(ProviderId("gmail".into())))
        .await
        .expect("gmail");
    assert_eq!(id.0, "gmail");
    assert_eq!(spec.info.name, "Gmail");
    assert_eq!(
        spec.info
            .scopes
            .iter()
            .map(|s| s.scope.0.as_str())
            .collect::<Vec<_>>(),
        ["openid", "email"],
        "the parent's connect and scope descriptions"
    );
    assert_eq!(spec.info.scopes[1].description, "Your email address");
    let net = FakeNet::offline();
    let c = Ctx::new();
    let (url, _) = redirect_of(&spec, &c.with(&net)).await;
    assert_eq!(url.host_str(), Some("accounts.google.com"));
    assert_eq!(query(&url)["client_id"], "cid", "the parent's OAuth app");
    let at = spec
        .endpoints
        .resolve(&config(&[]), &uri("/users/me/profile"))
        .expect("path");
    assert_eq!(
        at.as_str(),
        "https://gmail.googleapis.com/gmail/v1/users/me/profile",
        "its own base URL"
    );
}

#[tokio::test]
async fn the_check_reports_missing_sections_unknown_aliases_and_cycles() {
    let orphan = "id: orphan\nname: Orphan\napi: { base_url: https://a.example.com, auth: { kind: bearer } }\nidentify: { request: GET /, account_id: /id, label: /id }\n";
    let cat = catalog(
        &[
            orphan,
            "id: stray\nname: Stray\nalias: nowhere\n",
            "id: loop_a\nname: Loop A\nalias: loop_b\n",
            "id: loop_b\nname: Loop B\nalias: loop_a\n",
            NOTION,
            NOTION,
        ],
        &[("notion", oauth_secrets())],
    );
    let Err(Error::Invalid(problems)) = cat.check().await else {
        panic!("problems expected")
    };
    for words in [
        &["orphan", "connect"][..],
        &["stray", "alias", "nowhere"],
        &["loop_a", "alias", "loop_b"],
        &["notion", "id", "defined twice"],
    ] {
        assert!(
            problems
                .lines()
                .any(|l| words.iter().all(|w| l.contains(w))),
            "{words:?} in:\n{problems}"
        );
    }
}

// =====================================================================
// Review fixes
// =====================================================================

#[tokio::test]
async fn a_code_is_exchanged_as_the_client_the_consent_was_asked_for() {
    let net = FakeNet::new(|_| reply(200, r#"{"access_token":"t"}"#));
    let before = spec(NOTION, &oauth_secrets());
    let c = Ctx::new();
    let ctx = c.with(&net);
    let (url, st) = redirect_of(&before, &ctx).await;
    assert_eq!(query(&url)["client_id"], "cid");
    let cb = || callback(&[("state", &query(&url)["state"]), ("code", "c")]);

    // The spec is rebuilt with a rotated client before the browser is back.
    let rotated = ProviderSecrets {
        clients: Some(ClientSet {
            current: client("new-cid", "new-secret", ClientAuth::Basic),
            retired: vec![client("cid", "csecret", ClientAuth::Basic)],
        }),
        keys: BTreeMap::new(),
    };
    let after = spec(NOTION, &rotated);
    let Ok(Advance::Done(grant)) = after.connect.advance(&ctx, st.clone(), cb()).await else {
        panic!("done")
    };
    assert_eq!(grant.client, Some(ClientId("cid".into())));
    assert_eq!(
        net.seen()[0].header("authorization"),
        format!("Basic {}", STANDARD.encode("cid:csecret")),
        "the code is exchanged as the client it was issued to"
    );

    // A client the secrets no longer hold: start again, nothing sent.
    let gone = ProviderSecrets {
        clients: Some(ClientSet {
            current: client("new-cid", "new-secret", ClientAuth::Basic),
            retired: vec![],
        }),
        keys: BTreeMap::new(),
    };
    let res = spec(NOTION, &gone).connect.advance(&ctx, st, cb()).await;
    assert!(matches!(res.err(), Some(Error::Invalid(_))));
    assert_eq!(net.seen().len(), 1);
}

#[test]
fn a_token_endpoints_refusal_is_logged_as_a_fixed_kind() {
    use super::oauth::refusal_kind;
    assert_eq!(refusal_kind("invalid_client"), "invalid_client");
    assert_eq!(refusal_kind("unauthorized_client"), "unauthorized_client");
    assert_eq!(refusal_kind("invalid_grant"), "invalid_grant");
    for vendor_text in ["http_400", "temporarily_unavailable", "<script>", ""] {
        assert_eq!(refusal_kind(vendor_text), "other", "{vendor_text:?}");
    }
}

#[test]
fn only_default_scopes_are_listed_so_begin_never_asks_for_a_described_one() {
    let def = GOOGLE.replace(
        "scope_descriptions: { email: Your email address }",
        "scope_descriptions: { email: Your email address, drive: Your files }",
    );
    let spec = spec(&def, &oauth_secrets());
    let listed: Vec<(&str, &str)> = spec
        .info
        .scopes
        .iter()
        .map(|s| (s.scope.0.as_str(), s.description.as_str()))
        .collect();
    assert_eq!(
        listed,
        [("openid", "openid"), ("email", "Your email address")],
        "a described optional scope is not a default"
    );
}

#[tokio::test]
async fn a_users_own_client_refused_is_their_grant_ending() {
    let def = r#"
id: cc
name: CC
connect:
  kind: form
  credential: { client_credentials: { token_url: https://auth.cc.example.com/token } }
  fields:
    - { name: client_id, label: Client ID }
    - { name: client_secret, label: Client secret, secret: true }
api: { base_url: https://api.cc.example.com, auth: { kind: bearer } }
identify: { request: GET /me, account_id: /id, label: /id }
"#;
    let spec = spec(def, &ProviderSecrets::default());
    let credential = Credential::ClientCredentials {
        client_id: "theirs".into(),
        client_secret: Secret("rotated".into()),
        token: None,
    };
    for error in ["invalid_client", "unauthorized_client"] {
        let net = FakeNet::new(move |_| reply(401, &format!(r#"{{"error":"{error}"}}"#)));
        let r = spec
            .refresher
            .as_ref()
            .expect("a refresher")
            .refresh(&credential, &config(&[]), &net)
            .await;
        assert!(matches!(r, Ok(Refreshed::Revoked)), "{error}");
    }
    let net = FakeNet::new(|_| reply(400, r#"{"error":"invalid_scope"}"#));
    let r = spec
        .refresher
        .as_ref()
        .expect("a refresher")
        .refresh(&credential, &config(&[]), &net)
        .await;
    assert!(matches!(r, Err(Error::Unavailable)), "any other refusal");
}

#[tokio::test]
async fn a_refused_app_jwt_is_unavailable_and_a_gone_installation_is_revoked() {
    let spec = spec(GITHUB_APP, &github_secrets());
    let refresher = spec.refresher.as_ref().expect("a refresher");
    let cfg = config(&[("installation_id", "42")]);
    for (status, revoked) in [(401, false), (403, true), (404, true)] {
        let net = FakeNet::new(move |_| reply(status, r#"{"message":"no"}"#));
        let r = refresher.refresh(&token("old", None), &cfg, &net).await;
        match (revoked, r) {
            (true, Ok(Refreshed::Revoked)) | (false, Err(Error::Unavailable)) => {}
            (_, other) => panic!("{status}: {:?}", other.err()),
        }
    }
}

// =====================================================================
// Mutation-testing gaps (see MUTANTS.md)
// =====================================================================

const KEY_FORM: &str = r#"
id: acme
name: Acme
connect:
  kind: form
  credential: key
  fields: [{ name: api_key, label: API key, secret: true }]
api: { base_url: https://api.acme.com, auth: { kind: bearer } }
identify: { request: GET /me, account_id: /id, label: /name }
"#;

/// A change to a definition, for table-driven checks.
type Edit = Box<dyn FnOnce(&mut ProviderDef)>;

/// `KEY_FORM` changed by `edit`, built with OAuth secrets: its problems.
fn problems_of(edit: impl FnOnce(&mut ProviderDef)) -> Vec<Problem> {
    let mut def = parse(KEY_FORM);
    edit(&mut def);
    let clock = clock();
    match build(
        &def,
        &Inputs {
            secrets: &oauth_secrets(),
            hooks: &Hooks::builtin(),
            clock: &clock,
        },
    ) {
        Ok(_) => vec![],
        Err(list) => list,
    }
}

fn api_mut(def: &mut ProviderDef) -> &mut crate::provider_def::ApiDef {
    def.api.as_mut().expect("api")
}

#[test]
fn every_common_field_is_checked() {
    assert!(problems_of(|_| {}).is_empty(), "the base definition builds");
    let cases: Vec<(&str, &str, Edit)> = vec![
        (
            "id",
            "lowercase",
            Box::new(|d| d.id = ProviderId("Acme".into())),
        ),
        (
            "id",
            "lowercase",
            Box::new(|d| d.id = ProviderId("a.b".into())),
        ),
        (
            "id",
            "lowercase",
            Box::new(|d| d.id = ProviderId("a".repeat(64))),
        ),
        ("name", "needs a name", Box::new(|d| d.name = "  ".into())),
        (
            "icon_url",
            "https",
            Box::new(|d| d.icon_url = Some("http://acme.com/i.svg".into())),
        ),
        (
            "api.mcp_endpoint",
            "fixed path",
            Box::new(|d| api_mut(d).mcp_endpoint = Some("mcp".into())),
        ),
        (
            "api.mcp_endpoint",
            "fixed path",
            Box::new(|d| api_mut(d).mcp_endpoint = Some("/m?x=1".into())),
        ),
        (
            "api.mcp_endpoint",
            "fixed path",
            Box::new(|d| api_mut(d).mcp_endpoint = Some("/{a}".into())),
        ),
        (
            "api.mcp_endpoint",
            "fixed path",
            Box::new(|d| api_mut(d).mcp_endpoint = Some("/a/../b".into())),
        ),
        (
            "api.auth.template",
            "{token}",
            Box::new(|d| {
                api_mut(d).auth = crate::provider_def::AuthDef::Header {
                    name: "X-Key".into(),
                    template: "Key {token} {x".into(),
                }
            }),
        ),
        (
            "api.auth.template",
            "{token}",
            Box::new(|d| {
                api_mut(d).auth = crate::provider_def::AuthDef::Header {
                    name: "X-Key".into(),
                    template: "Key".into(),
                }
            }),
        ),
        (
            "api.auth.name",
            "not a header",
            Box::new(|d| {
                api_mut(d).auth = crate::provider_def::AuthDef::Header {
                    name: "Cookie".into(),
                    template: "{token}".into(),
                }
            }),
        ),
        (
            "api.auth.name",
            "parameter name",
            Box::new(|d| api_mut(d).auth = crate::provider_def::AuthDef::Query { name: "".into() }),
        ),
        (
            "identify.request",
            "GET /path",
            Box::new(|d| d.identify.as_mut().expect("identify").request = "GET me".into()),
        ),
        (
            "identify.request",
            "GET /path",
            Box::new(|d| d.identify.as_mut().expect("identify").request = "GET /{x}".into()),
        ),
        (
            "identify.request",
            "GET /path",
            Box::new(|d| d.identify.as_mut().expect("identify").request = "DELETE /me".into()),
        ),
    ];
    for (at, problem, edit) in cases {
        let errs = problems_of(edit);
        assert!(has(&errs, at, problem), "{at}: {problem}\n{errs:#?}");
    }
    // Fine as they are.
    for edit in [
        Box::new(|d: &mut ProviderDef| d.id = ProviderId("a-b_c9".into())) as Edit,
        Box::new(|d| d.icon_url = Some("https://acme.com/i.svg".into())),
        Box::new(|d| api_mut(d).mcp_endpoint = Some("/".into())),
        Box::new(|d| api_mut(d).mcp_endpoint = Some("/v1/mcp".into())),
        Box::new(|d| {
            api_mut(d).auth = crate::provider_def::AuthDef::Header {
                name: "Authorization".into(),
                template: "Token {token}".into(),
            }
        }),
        Box::new(|d| d.identify.as_mut().expect("identify").request = "POST /me?x=1".into()),
    ] {
        let errs = problems_of(edit);
        assert!(errs.is_empty(), "{errs:#?}");
    }
}

#[test]
fn form_fields_must_fit_their_credential_and_the_signer() {
    let form = |credential: &str, fields: &str, auth: &str| {
        format!(
            "id: f\nname: F\nconnect:\n  kind: form\n  credential: {credential}\n  fields: {fields}\napi: {{ base_url: https://api.f.example.com, auth: {auth} }}\nidentify: {{ request: GET /me, account_id: /id, label: /id }}\n"
        )
    };
    let none = ProviderSecrets::default();
    let cases = [
        (
            form("key", "[{ name: k, label: K }]", "{ kind: bearer }"),
            "connect.fields",
            "must be secret",
        ),
        (
            form(
                "key",
                "[{ name: k, label: K, secret: true }, { name: j, label: J, secret: true }]",
                "{ kind: bearer }",
            ),
            "connect.fields",
            "exactly one",
        ),
        (
            form(
                "basic",
                "[{ name: username, label: U }, { name: password, label: P }]",
                "{ kind: basic }",
            ),
            "connect.fields",
            "`password` must be secret",
        ),
        (
            form(
                "basic",
                "[{ name: username, label: U, config: true }, { name: password, label: P, secret: true }]",
                "{ kind: basic }",
            ),
            "connect.fields",
            "cannot be config",
        ),
        (
            form(
                "basic",
                "[{ name: username, label: U }, { name: password, label: P, secret: true }]",
                "{ kind: bearer }",
            ),
            "api.auth",
            "Basic credential",
        ),
        (
            form(
                "signing_secret",
                "[{ name: key_id, label: K }, { name: secret, label: S, secret: true }, { name: region, label: R, config: true }]",
                "{ kind: bearer }",
            ),
            "api.auth",
            "SigningSecret credential",
        ),
        (
            form(
                "signing_secret",
                "[{ name: key_id, label: K }, { name: secret, label: S, secret: true }, { name: region, label: R, config: true }]",
                "{ kind: sigv4, service: S3 }",
            ),
            "api.auth.service",
            "AWS service",
        ),
    ];
    for (def, at, problem) in cases {
        let errs = errors(&def, &none);
        assert!(has(&errs, at, problem), "{at}: {problem}\n{def}\n{errs:#?}");
    }
    let fine = form(
        "signing_secret",
        "[{ name: key_id, label: K }, { name: secret, label: S, secret: true }, { name: region, label: R, config: true }]",
        "{ kind: sigv4, service: s3 }",
    );
    let _ = spec(&fine, &none);
}

#[tokio::test]
async fn a_value_takes_the_shape_of_every_url_it_fills() {
    // `tenant` fills only the authorize and token hosts (the base URL is
    // fixed), so it must still be one DNS label.
    let oauth = r#"
id: t
name: T
connect:
  kind: oauth2_code
  authorize_url: "https://{tenant}.auth.example.com/authorize"
  token_url: "https://{tenant}.auth.example.com/token"
  ask_first: [{ name: tenant, label: Tenant, config: true }]
api: { base_url: https://api.example.com, auth: { kind: bearer } }
identify: { request: GET /me, account_id: /id, label: /id }
"#;
    let cc = r#"
id: c
name: C
connect:
  kind: form
  credential: { client_credentials: { token_url: "https://{tenant}.auth.example.com/token" } }
  fields:
    - { name: tenant, label: Tenant, config: true }
    - { name: client_id, label: Client ID }
    - { name: client_secret, label: Client secret, secret: true }
api: { base_url: https://api.example.com, auth: { kind: bearer } }
identify: { request: GET /me, account_id: /id, label: /id }
"#;
    let net = FakeNet::offline();
    let c = Ctx::new();
    let ctx = c.with(&net);
    for (def, s) in [(oauth, oauth_secrets()), (cc, ProviderSecrets::default())] {
        let spec = spec(def, &s);
        let (_, st) = start(&spec, &ctx).await;
        let typed = form(&[
            ("tenant", "a.b"),
            ("client_id", "x"),
            ("client_secret", "y"),
        ]);
        let res = spec.connect.advance(&ctx, st, typed).await;
        assert!(
            matches!(&res, Ok(Advance::Show(Step::Form(f), _)) if f.iter().any(|f| f.name == "tenant" && f.note.is_some())),
            "{def}: {:?}",
            res.err()
        );
    }
}

#[test]
fn an_empty_provider_key_is_missing() {
    let mut s = github_secrets();
    s.keys.insert("app_id".into(), Secret(String::new()));
    assert!(has(&errors(GITHUB_APP, &s), "secrets.app_id", "missing"));
}

#[test]
fn hooks_for_every_part_are_found_and_applied() {
    let mut hooks = Hooks::builtin();
    hooks.endpoints.insert(
        "fixed".into(),
        Hook::new(|i| i.standard.ok_or_else(|| "no standard".to_owned())),
    );
    hooks.signer.insert(
        "plain".into(),
        Hook::new(|_| Ok(Box::new(super::call::BasicSigner) as Box<dyn Signer>)),
    );
    hooks.refresher.insert(
        "none".into(),
        Hook::new(|i| i.standard.ok_or_else(|| "no standard".to_owned())),
    );
    let def = NOTION.replace(
        "identify:\n",
        "hooks: { endpoints: fixed, signer: plain, refresher: none }\nidentify:\n",
    );
    let spec = build_with(&def, &oauth_secrets(), &hooks).expect("every hook is found");
    let mut req = http::Request::get("https://api.notion.com/v1/users/me")
        .body(Bytes::new())
        .expect("request");
    spec.signer
        .sign(&Credential::Key(Secret("k".into())), &config(&[]), &mut req)
        .expect("signs");
    assert!(
        req.headers()["authorization"]
            .to_str()
            .expect("ascii")
            .starts_with("Basic "),
        "the signer hook replaced the bearer signer"
    );
    // A hook failing to build is a problem at its part.
    hooks.refresher.insert(
        "broken".into(),
        Hook::new(|_| Err("cannot build".to_owned())),
    );
    let def = NOTION.replace("identify:\n", "hooks: { refresher: broken }\nidentify:\n");
    let errs = build_with(&def, &oauth_secrets(), &hooks)
        .err()
        .expect("problems");
    assert!(has(&errs, "hooks.refresher", "cannot build"), "{errs:#?}");
}

#[tokio::test]
async fn a_comma_cannot_smuggle_a_scope_into_a_comma_joined_list() {
    let comma = NOTION.replace(
        "identify:\n",
        "hooks: { connect: comma_scopes }\nidentify:\n",
    );
    let net = FakeNet::offline();
    let mut c = Ctx::new();
    c.scopes = vec![Scope("read,admin".into())];
    let res = spec(&comma, &oauth_secrets())
        .connect
        .advance(&c.with(&net), FlowState::default(), Input::Start)
        .await;
    assert!(matches!(res.err(), Some(Error::Invalid(_))));
    // Space-joined, a comma is just part of the scope.
    let (url, _) = redirect_of(&spec(NOTION, &oauth_secrets()), &c.with(&net)).await;
    assert_eq!(query(&url)["scope"], "read,admin");
}

#[test]
fn every_credential_shape_signs() {
    let mut req = http::Request::get("https://api.example.com/x")
        .body(Bytes::new())
        .expect("request");
    let cc = Credential::ClientCredentials {
        client_id: "id".into(),
        client_secret: Secret("s".into()),
        token: Some((Secret("minted".into()), NOW + 60)),
    };
    super::call::BearerSigner
        .sign(&cc, &config(&[]), &mut req)
        .expect("a client-credentials token signs");
    assert_eq!(req.headers()["authorization"], "Bearer minted");
    let basic = |c: &Credential| {
        let mut req = http::Request::get("https://api.example.com/x")
            .body(Bytes::new())
            .expect("request");
        super::call::BasicSigner
            .sign(c, &config(&[]), &mut req)
            .map(|()| {
                req.headers()["authorization"]
                    .to_str()
                    .expect("ascii")
                    .to_owned()
            })
    };
    let pair = Credential::Basic {
        username: "u".into(),
        password: Secret("p".into()),
    };
    assert_eq!(
        basic(&pair),
        Ok(format!("Basic {}", STANDARD.encode("u:p")))
    );
    assert_eq!(
        basic(&Credential::Key(Secret("k".into()))),
        Ok(format!("Basic {}", STANDARD.encode("k:"))),
        "a key is the username with an empty password"
    );
    assert_eq!(basic(&token("t", None)), Err(Error::Unavailable));
}

#[test]
fn sigv4_encodes_paths_and_queries_as_aws_does() {
    use super::sigv4::encode;
    assert_eq!(encode("a b/c~d", false), "a%20b/c~d");
    assert_eq!(
        encode("a/b", true),
        "a%2Fb",
        "a query value encodes its slash"
    );
    let s3 = Sigv4Signer {
        service: "s3".into(),
        clock: clock(),
    };
    let iam = Sigv4Signer {
        service: "iam".into(),
        clock: clock(),
    };
    assert_eq!(
        s3.canonical_path("/a%20b"),
        "/a%20b",
        "S3 signs the path as sent"
    );
    assert_eq!(iam.canonical_path("/a%20b"), "/a%2520b");
}

#[test]
fn hook_classifiers_read_only_what_they_need() {
    let slack = spec(SLACK, &oauth_secrets());
    let text = head(200, &[("content-type", "text/plain")]);
    assert_eq!(slack.classify.peek(&text), 0, "only JSON bodies are read");
    let json = head(
        200,
        &[("content-type", "application/json"), ("retry-after", "7")],
    );
    assert_eq!(
        slack
            .classify
            .classify(&json, br#"{"ok":false,"error":"ratelimited"}"#),
        Verdict::RateLimited {
            retry_after_secs: 7
        }
    );
    let google = spec(GOOGLE, &oauth_secrets());
    let peek = |status, ct: &str| google.classify.peek(&head(status, &[("content-type", ct)]));
    assert_eq!(peek(403, "application/json"), 4 * 1024);
    assert_eq!(peek(403, "text/html"), 0);
    assert_eq!(peek(200, "application/json"), 0);
}

#[tokio::test]
async fn revoker_hooks_send_what_their_provider_takes() {
    let github = r#"
id: gh
name: GitHub
connect:
  kind: oauth2_code
  authorize_url: https://github.com/login/oauth/authorize
  token_url: https://github.com/login/oauth/access_token
api: { base_url: https://api.github.com, auth: { kind: bearer } }
identify: { request: GET /user, account_id: /id, label: /login }
hooks: { revoker: github_revoke }
"#;
    let net = FakeNet::new(|_| reply(204, ""));
    let spec = spec(github, &oauth_secrets());
    let revoker = spec.revoker.as_ref().expect("a revoker");
    revoker
        .revoke(&token("gho_1", None), &config(&[]), &net)
        .await
        .expect("revoked");
    let sent = &net.seen()[0];
    assert_eq!(
        (sent.method.as_str(), sent.url.as_str()),
        ("DELETE", "https://api.github.com/applications/cid/token")
    );
    assert_eq!(sent.json(), serde_json::json!({ "access_token": "gho_1" }));
    assert_eq!(
        sent.header("authorization"),
        format!("Basic {}", STANDARD.encode("cid:csecret"))
    );
    // 429 and 5xx retry later; any other refusal is the provider's no.
    for (status, unavailable) in [(429, true), (502, true), (404, false)] {
        let net = FakeNet::new(move |_| reply(status, ""));
        match revoker
            .revoke(&token("gho_1", None), &config(&[]), &net)
            .await
        {
            Err(Error::Unavailable) if unavailable => {}
            Err(Error::Invalid(_)) if !unavailable => {}
            other => panic!("{status}: {other:?}"),
        }
    }
}

#[test]
fn an_app_key_never_prints() {
    let key = super::github::AppKey::parse(&test_app_pem()).expect("a key");
    assert_eq!(format!("{key:?}"), "AppKey(***)");
}

#[test]
fn secrets_compare_whole_and_scalars_are_never_empty() {
    assert!(same("abc", "abc"));
    for (a, b) in [("abc", "abd"), ("abc", "ab"), ("abc", "xbc"), ("", "a")] {
        assert!(!same(a, b), "{a:?} {b:?}");
    }
    assert_eq!(scalar(&serde_json::json!("")), None);
    assert_eq!(scalar(&serde_json::json!("x")), Some("x".into()));
    assert_eq!(scalar(&serde_json::json!(42)), Some("42".into()));
    assert_eq!(scalar(&serde_json::json!(null)), None);
}

/// (year, month, day, hour, minute, second).
type Civil = (i64, i64, i64, u64, u64, u64);

#[test]
fn civil_time_round_trips_through_the_calendar() {
    // (unix seconds, the date and time it is)
    let known: [(u64, Civil); 6] = [
        (0, (1970, 1, 1, 0, 0, 0)),
        (951_782_400, (2000, 2, 29, 0, 0, 0)),
        (1_709_210_096, (2024, 2, 29, 12, 34, 56)),
        (1_735_689_599, (2024, 12, 31, 23, 59, 59)),
        (4_107_542_400, (2100, 3, 1, 0, 0, 0)),
        (1_800_000_000, (2027, 1, 15, 8, 0, 0)),
    ];
    for (secs, date) in known {
        assert_eq!(civil(secs), date, "{secs}");
        let (y, m, d, h, mi, s) = date;
        assert_eq!(
            parse_utc(&format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")),
            Some(secs)
        );
        assert_eq!(
            u64::try_from(days_from_civil(y, m, d) * 86_400).expect("after 1970")
                + h * 3600
                + mi * 60
                + s,
            secs
        );
    }
    for bad in [
        "2027-01-15 08:00:00Z",
        "2027/01-15T08:00:00Z",
        "2027-01/15T08:00:00Z",
        "2027-01-15T08-00:00Z",
        "2027-01-15T08:00-00Z",
        "2027-01-15T08:00:00+",
        "2027-01-15T08:00:00",
        "2027-01-15T08:00:0xZ",
    ] {
        assert_eq!(parse_utc(bad), None, "{bad}");
    }
}

#[tokio::test]
async fn a_built_spec_is_reused_until_its_ttl_then_rebuilt_from_fresh_secrets() {
    struct Moving(AtomicU64);
    impl Clock for Moving {
        fn now(&self) -> u64 {
            self.0.load(Ordering::Relaxed)
        }
    }
    struct Swappable(Mutex<ProviderSecrets>);
    #[async_trait]
    impl Secrets for Swappable {
        async fn provider(&self, _: &ProviderId) -> Result<ProviderSecrets> {
            Ok(self
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone())
        }
    }
    let clock = Arc::new(Moving(AtomicU64::new(NOW)));
    let secrets = Arc::new(Swappable(Mutex::new(oauth_secrets())));
    let cat = DefinitionCatalog::new(
        vec![parse(NOTION)],
        CatalogEnv {
            secrets: secrets.clone(),
            clients: Arc::new(NoClients),
            clock: clock.clone(),
            public_origin: Url::parse("https://connect.example.com").expect("url"),
        },
    );
    let id = ProviderId("notion".into());
    let first = cat.get(&id, &config(&[])).await.expect("built");
    assert_eq!(client_of(&first).await, "cid");
    *secrets.0.lock().unwrap_or_else(PoisonError::into_inner) = ProviderSecrets {
        clients: Some(ClientSet {
            current: client("rotated", "s", ClientAuth::Basic),
            retired: vec![],
        }),
        keys: BTreeMap::new(),
    };
    clock.0.store(NOW + 299, Ordering::Relaxed);
    let again = cat.get(&id, &config(&[])).await.expect("cached");
    assert!(Arc::ptr_eq(&first, &again), "reused inside the TTL");
    clock.0.store(NOW + 300, Ordering::Relaxed);
    let fresh = cat.get(&id, &config(&[])).await.expect("rebuilt");
    assert!(!Arc::ptr_eq(&first, &fresh), "rebuilt at the TTL");
    assert_eq!(client_of(&fresh).await, "rotated");
}

#[tokio::test]
async fn an_alias_through_another_alias_names_the_link_that_breaks() {
    let cat = catalog(
        &[
            "id: a\nname: A\nalias: b\n",
            "id: b\nname: B\nalias: gone\n",
        ],
        &[],
    );
    let Err(Error::Invalid(problems)) = cat.check().await else {
        panic!("problems expected")
    };
    assert!(
        problems
            .lines()
            .any(|l| l.starts_with("a: alias") && l.contains("(through b)")),
        "{problems}"
    );
    assert!(
        problems
            .lines()
            .any(|l| l.starts_with("b: alias") && !l.contains("through")),
        "{problems}"
    );
}

#[tokio::test]
async fn an_mcp_oauth_definitions_own_fields_are_checked() {
    let def = r#"
id: m
name: M
connect: { kind: mcp_oauth, scopes: ["a b"], params: { state: x } }
api: { base_url: https://mcp.m.example.com, auth: { kind: bearer } }
identify: { request: POST /, account_id: /id, label: /id }
"#;
    let Err(Error::Invalid(problems)) = catalog(&[def], &[]).check().await else {
        panic!("problems expected")
    };
    for (at, word) in [
        ("connect.scopes[0]", "spaces"),
        ("connect.params.state", "set by the service"),
        ("api.mcp_endpoint", "MCP endpoint"),
    ] {
        assert!(
            problems.lines().any(|l| l.contains(at) && l.contains(word)),
            "{at} {word}:\n{problems}"
        );
    }
}

/// The client ID a spec's consent redirect names.
async fn client_of(spec: &ProviderSpec) -> String {
    let net = FakeNet::offline();
    let c = Ctx::new();
    let (url, _) = redirect_of(spec, &c.with(&net)).await;
    query(&url)["client_id"].clone()
}
