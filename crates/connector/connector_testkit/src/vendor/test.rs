//! The vendor's own tests: each refusal proved by one test, each profile
//! driven by hand (authorize → token → API → refresh → revoke), and every
//! control. Requests are written out the way the service must write them.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use connector_core::model::{ClientAuth, Error};
use http_body_util::BodyExt;
use rsa::RsaPrivateKey;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::signature::{SignatureEncoding, Signer};
use serde_json::{Value, json};
use sha2::Sha256;

use super::*;
use crate::clock::{ManualClock, T0};
use crate::modes;

const REDIRECT: &str = "https://connect.macro.com/v1/oauth/callback";
/// RFC 7636 Appendix B.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
const CIMD_URL: &str = "https://connect.macro.com/v1/oauth/client-metadata.json";

const NOTION_AUTHORIZE: &str = "https://api.notion.com/v1/oauth/authorize";
const NOTION_TOKEN: &str = "https://api.notion.com/v1/oauth/token";
const NOTION_ME: &str = "https://api.notion.com/v1/users/me";
const GOOGLE_AUTHORIZE: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN: &str = "https://oauth2.googleapis.com/token";

/// How a test's request authenticates its client.
enum Auth<'a> {
    Basic(&'a str, &'a str),
    Post(&'a str, &'a str),
    Public(&'a str),
    Nothing,
}

struct Rig {
    clock: Arc<ManualClock>,
    canaries: Canaries,
    vendor: FakeVendor,
    secrets: ProviderSecrets,
    name: String,
}

fn rig(profile: Profile) -> Rig {
    let clock = Arc::new(ManualClock::new(T0));
    let canaries = Canaries::new(7);
    let vendor = FakeVendor::new(clock.clone(), canaries.clone());
    let name = profile.name.clone();
    let secrets = vendor.install(profile, &Url::parse(REDIRECT).unwrap());
    Rig {
        clock,
        canaries,
        vendor,
        secrets,
        name,
    }
}

fn rig_mode(mode: modes::Mode) -> Rig {
    rig(mode.profile)
}

fn url_with(base: &str, pairs: &[(&str, &str)]) -> Url {
    let mut u = Url::parse(base).unwrap();
    u.query_pairs_mut().extend_pairs(pairs);
    u
}

fn query(url: &Url) -> BTreeMap<String, String> {
    url.query_pairs().into_owned().collect()
}

fn body(res: &http::Response<Bytes>) -> Value {
    serde_json::from_slice(res.body()).unwrap_or(Value::Null)
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

impl Rig {
    fn client(&self) -> (String, String) {
        let c = &self.secrets.clients.as_ref().unwrap().current;
        (
            c.id.0.clone(),
            c.secret.as_ref().map(|s| s.0.clone()).unwrap_or_default(),
        )
    }

    fn controls(&self) -> Controls {
        self.vendor.controls(&self.name)
    }

    fn stats(&self) -> Stats {
        self.vendor.stats(&self.name)
    }

    async fn send(&self, req: http::Request<Bytes>) -> http::Response<Bytes> {
        self.vendor.send(req).await.expect("the vendor answers")
    }

    async fn get(&self, url: &str, headers: &[(&str, &str)]) -> http::Response<Bytes> {
        let mut req = http::Request::get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        self.send(req.body(Bytes::new()).unwrap()).await
    }

    async fn post_form(
        &self,
        url: &str,
        form: &[(&str, &str)],
        auth: &Auth<'_>,
    ) -> http::Response<Bytes> {
        let mut pairs: Vec<(&str, &str)> = form.to_vec();
        let mut req =
            http::Request::post(url).header("content-type", "application/x-www-form-urlencoded");
        match auth {
            Auth::Basic(id, secret) => {
                req = req.header(
                    "authorization",
                    format!("Basic {}", STANDARD.encode(format!("{id}:{secret}"))),
                );
            }
            Auth::Post(id, secret) => {
                pairs.extend([("client_id", *id), ("client_secret", *secret)])
            }
            Auth::Public(id) => pairs.push(("client_id", id)),
            Auth::Nothing => {}
        }
        let text = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish();
        self.send(req.body(Bytes::from(text)).unwrap()).await
    }

    async fn post_json(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        value: &Value,
    ) -> http::Response<Bytes> {
        let mut req = http::Request::post(url).header("content-type", "application/json");
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        self.send(req.body(Bytes::from(value.to_string())).unwrap())
            .await
    }

    /// A Notion-style authorize URL for the current client, with `extra`.
    fn notion_authorize(&self, extra: &[(&str, &str)]) -> Url {
        let (id, _) = self.client();
        let mut pairs = vec![
            ("response_type", "code"),
            ("client_id", id.as_str()),
            ("redirect_uri", REDIRECT),
            ("state", "s1"),
            ("owner", "user"),
        ];
        for (k, v) in extra {
            pairs.retain(|(pk, _)| pk != k);
            pairs.push((k, v));
        }
        url_with(NOTION_AUTHORIZE, &pairs)
    }

    fn notion_code(&self, account: &str) -> String {
        let back = self
            .vendor
            .browse(&self.notion_authorize(&[]), &Consent::approve(account))
            .unwrap();
        query(&back)["code"].clone()
    }

    async fn notion_exchange(&self, code: &str) -> http::Response<Bytes> {
        let (id, secret) = self.client();
        self.post_form(
            NOTION_TOKEN,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", REDIRECT),
            ],
            &Auth::Basic(&id, &secret),
        )
        .await
    }

    /// A Notion grant: (access, refresh).
    async fn notion_tokens(&self, account: &str) -> (String, String) {
        let code = self.notion_code(account);
        let res = self.notion_exchange(&code).await;
        assert_eq!(res.status(), 200, "{:?}", res.body());
        let b = body(&res);
        (
            b["access_token"].as_str().unwrap().to_owned(),
            b["refresh_token"].as_str().unwrap().to_owned(),
        )
    }

    fn google_authorize(&self, extra: &[(&str, &str)]) -> Url {
        let (id, _) = self.client();
        let mut pairs = vec![
            ("response_type", "code"),
            ("client_id", id.as_str()),
            ("redirect_uri", REDIRECT),
            ("state", "s1"),
            ("scope", "openid email"),
            ("code_challenge", CHALLENGE),
            ("code_challenge_method", "S256"),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ];
        for (k, v) in extra {
            pairs.retain(|(pk, _)| pk != k);
            pairs.push((k, v));
        }
        url_with(GOOGLE_AUTHORIZE, &pairs)
    }

    fn google_code(&self) -> String {
        let back = self
            .vendor
            .browse(&self.google_authorize(&[]), &Consent::approve("alice"))
            .unwrap();
        query(&back)["code"].clone()
    }

    async fn google_exchange(&self, code: &str, verifier: Option<&str>) -> http::Response<Bytes> {
        let (id, secret) = self.client();
        let mut form = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", REDIRECT),
        ];
        form.extend(verifier.map(|v| ("code_verifier", v)));
        self.post_form(GOOGLE_TOKEN, &form, &Auth::Post(&id, &secret))
            .await
    }

    async fn google_refresh(&self, refresh: &str) -> http::Response<Bytes> {
        let (id, secret) = self.client();
        self.post_form(
            GOOGLE_TOKEN,
            &[("grant_type", "refresh_token"), ("refresh_token", refresh)],
            &Auth::Post(&id, &secret),
        )
        .await
    }

    async fn google_me(&self, token: &str) -> http::Response<Bytes> {
        self.get(
            "https://www.googleapis.com/oauth2/v3/userinfo",
            &[("authorization", &bearer(token))],
        )
        .await
    }

    async fn bearer_get(&self, url: &str, token: &str) -> http::Response<Bytes> {
        self.get(url, &[("authorization", &bearer(token))]).await
    }

    async fn notion_me(&self, token: &str) -> http::Response<Bytes> {
        self.get(
            NOTION_ME,
            &[
                ("authorization", &bearer(token)),
                ("notion-version", "2022-06-28"),
            ],
        )
        .await
    }
}

/// A GitHub App JWT signed with `key` (PKCS#1 DER).
fn jwt(key: &[u8], iss: &str, iat: u64, exp: u64) -> String {
    let key = RsaPrivateKey::from_pkcs1_der(key).unwrap();
    let b64 = |v: &Value| URL_SAFE_NO_PAD.encode(v.to_string());
    let msg = format!(
        "{}.{}",
        b64(&json!({ "alg": "RS256", "typ": "JWT" })),
        b64(&json!({ "iat": iat, "exp": exp, "iss": iss }))
    );
    let sig = SigningKey::<Sha256>::new(key)
        .sign(msg.as_bytes())
        .to_bytes();
    format!("{msg}.{}", URL_SAFE_NO_PAD.encode(sig))
}

/// Mints an installation token for `installation` with a fresh JWT.
async fn mint(r: &Rig, key: &[u8], installation: &str) -> http::Response<Bytes> {
    let now = r.clock.now();
    let token = jwt(key, profile::APP_ID, now - 60, now + 540);
    r.post_json(
        &format!("https://api.github.com/app/installations/{installation}/access_tokens"),
        &[("authorization", &bearer(&token))],
        &json!({}),
    )
    .await
}

/// The DER of the app key the vendor handed out as PEM.
fn app_key_der(r: &Rig) -> Vec<u8> {
    use rsa::pkcs1::EncodeRsaPrivateKey;
    let pem = &r.secrets.keys[APP_PRIVATE_KEY].0;
    RsaPrivateKey::from_pkcs1_pem(pem)
        .unwrap()
        .to_pkcs1_der()
        .unwrap()
        .as_bytes()
        .to_vec()
}

fn cimd_document(redirect_uris: &[&str], method: &str) -> Bytes {
    Bytes::from(
        json!({
            "client_id": CIMD_URL,
            "client_name": "Macro",
            "redirect_uris": redirect_uris,
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": method,
        })
        .to_string(),
    )
}

fn serve_cimd(r: &Rig, doc: Bytes) {
    r.vendor.set_client_metadata(Arc::new(move |u: &Url| {
        (u.as_str() == CIMD_URL).then(|| doc.clone())
    }));
}

fn mcp_authorize(issuer: &str, client_id: &str, extra: &[(&str, &str)]) -> Url {
    let mut pairs = vec![
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", REDIRECT),
        ("state", "s1"),
        ("code_challenge", CHALLENGE),
        ("code_challenge_method", "S256"),
        ("scope", "mcp:read"),
    ];
    pairs.extend_from_slice(extra);
    url_with(&format!("{issuer}/authorize"), &pairs)
}

fn rpc(method: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": {} })
}

// =====================================================================
// Refusals, one test each
// =====================================================================

#[test]
fn a_wrong_redirect_uri_is_refused_without_a_redirect() {
    let r = rig_mode(modes::oauth_code());
    for bad in [
        "https://connect.macro.com/v1/oauth/callback/",
        "https://evil.example.com/v1/oauth/callback",
        "https://connect.macro.com/v1/oauth/callback?x=1",
    ] {
        let url = r.notion_authorize(&[("redirect_uri", bad)]);
        assert_eq!(
            r.vendor.browse(&url, &Consent::approve("alice")),
            Err(Refusal::RedirectUriMismatch),
            "{bad}"
        );
    }
    assert_eq!(r.stats().authorizations, 0);
}

#[test]
fn a_wrong_client_id_is_refused() {
    let r = rig_mode(modes::oauth_code());
    let url = r.notion_authorize(&[("client_id", "someone-else")]);
    assert_eq!(
        r.vendor.browse(&url, &Consent::approve("alice")),
        Err(Refusal::UnknownClient)
    );
}

#[test]
fn a_missing_state_is_refused() {
    let r = rig_mode(modes::oauth_code());
    let mut url = r.notion_authorize(&[]);
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .into_owned()
        .filter(|(k, _)| k != "state")
        .collect();
    url.query_pairs_mut().clear().extend_pairs(kept);
    assert_eq!(
        r.vendor.browse(&url, &Consent::approve("alice")),
        Err(Refusal::MissingState)
    );
    let empty = r.notion_authorize(&[("state", "")]);
    assert_eq!(
        r.vendor.browse(&empty, &Consent::approve("alice")),
        Err(Refusal::MissingState)
    );
}

#[test]
fn a_parameter_the_definition_fixes_is_required() {
    let r = rig_mode(modes::oauth_pkce_rotating());
    let url = r.google_authorize(&[("access_type", "online")]);
    assert!(matches!(
        r.vendor.browse(&url, &Consent::approve("alice")),
        Err(Refusal::BadRequest(m)) if m.contains("access_type")
    ));
}

#[test]
fn authorize_without_pkce_is_refused_where_required() {
    let r = rig_mode(modes::oauth_pkce_rotating());
    let mut url = r.google_authorize(&[]);
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .into_owned()
        .filter(|(k, _)| !k.starts_with("code_challenge"))
        .collect();
    url.query_pairs_mut().clear().extend_pairs(kept);
    assert_eq!(
        r.vendor.browse(&url, &Consent::approve("alice")),
        Err(Refusal::PkceRequired)
    );
    let plain = r.google_authorize(&[("code_challenge_method", "plain")]);
    assert_eq!(
        r.vendor.browse(&plain, &Consent::approve("alice")),
        Err(Refusal::PkceRequired)
    );
}

#[test]
fn an_unknown_account_is_refused() {
    let r = rig_mode(modes::oauth_code());
    assert_eq!(
        r.vendor
            .browse(&r.notion_authorize(&[]), &Consent::approve("mallory")),
        Err(Refusal::UnknownAccount)
    );
}

#[test]
fn decline_sends_access_denied() {
    let r = rig_mode(modes::oauth_code());
    let back = r
        .vendor
        .browse(&r.notion_authorize(&[]), &Consent::Decline)
        .unwrap();
    assert_eq!(back.as_str().split('?').next(), Some(REDIRECT));
    assert_eq!(
        query(&back),
        BTreeMap::from([
            ("error".to_owned(), "access_denied".to_owned()),
            ("state".to_owned(), "s1".to_owned()),
        ])
    );
    assert_eq!(r.stats().authorizations, 0);
}

#[tokio::test]
async fn a_reused_code_is_refused_and_ends_its_grant() {
    let r = rig_mode(modes::oauth_code());
    let code = r.notion_code("alice");
    let first = r.notion_exchange(&code).await;
    assert_eq!(first.status(), 200);
    let access = body(&first)["access_token"].as_str().unwrap().to_owned();
    let second = r.notion_exchange(&code).await;
    assert_eq!(second.status(), 400);
    assert_eq!(body(&second)["error"], "invalid_grant");
    assert_eq!(
        r.notion_me(&access).await.status(),
        401,
        "a replay ends the grant"
    );
    assert_eq!(r.stats().code_exchanges, 1);
}

#[tokio::test]
async fn a_wrong_pkce_verifier_is_refused() {
    let r = rig_mode(modes::oauth_pkce_rotating());
    let code = r.google_code();
    let wrong = "x".repeat(43);
    let res = r.google_exchange(&code, Some(&wrong)).await;
    assert_eq!(res.status(), 400);
    assert_eq!(body(&res)["error"], "invalid_grant");
}

#[tokio::test]
async fn a_missing_pkce_verifier_is_refused() {
    let r = rig_mode(modes::oauth_pkce_rotating());
    let code = r.google_code();
    let res = r.google_exchange(&code, None).await;
    assert_eq!(res.status(), 400);
    assert_eq!(body(&res)["error"], "invalid_grant");
}

#[tokio::test]
async fn a_code_exchanged_with_another_redirect_uri_is_refused() {
    let r = rig_mode(modes::oauth_code());
    let code = r.notion_code("alice");
    let (id, secret) = r.client();
    let res = r
        .post_form(
            NOTION_TOKEN,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                (
                    "redirect_uri",
                    "https://connect.dev.macro.com/v1/oauth/callback",
                ),
            ],
            &Auth::Basic(&id, &secret),
        )
        .await;
    assert_eq!(res.status(), 400);
    assert_eq!(body(&res)["error"], "invalid_grant");
}

#[tokio::test]
async fn a_spent_rotating_refresh_token_is_refused() {
    let r = rig_mode(modes::oauth_pkce_rotating());
    let res = r.google_exchange(&r.google_code(), Some(VERIFIER)).await;
    let first = body(&res)["refresh_token"].as_str().unwrap().to_owned();
    let res = r.google_refresh(&first).await;
    assert_eq!(res.status(), 200);
    assert_ne!(
        body(&res)["refresh_token"].as_str().unwrap(),
        first,
        "rotated"
    );
    let again = r.google_refresh(&first).await;
    assert_eq!(again.status(), 400);
    assert_eq!(body(&again)["error"], "invalid_grant");
    let s = r.stats();
    assert_eq!((s.refreshes, s.refused_refreshes), (1, 1));
}

#[tokio::test]
async fn the_wrong_client_auth_style_is_invalid_client() {
    // Basic profile, credentials in the body.
    let notion = rig_mode(modes::oauth_code());
    let code = notion.notion_code("alice");
    let (id, secret) = notion.client();
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", REDIRECT),
    ];
    let res = notion
        .post_form(NOTION_TOKEN, &form, &Auth::Post(&id, &secret))
        .await;
    assert_eq!(res.status(), 401);
    assert_eq!(body(&res)["error"], "invalid_client");

    // Body profile, credentials in a Basic header.
    let google = rig_mode(modes::oauth_pkce_rotating());
    let code = google.google_code();
    let (id, secret) = google.client();
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", REDIRECT),
        ("code_verifier", VERIFIER),
    ];
    let res = google
        .post_form(GOOGLE_TOKEN, &form, &Auth::Basic(&id, &secret))
        .await;
    assert_eq!(res.status(), 401);
    assert_eq!(body(&res)["error"], "invalid_client");

    // Both at once (a Basic header and `client_secret` in the body) is
    // refused whichever style the profile wants, even with the right secret.
    for (r, url, code, form) in [
        (
            &notion,
            NOTION_TOKEN,
            notion.notion_code("alice"),
            &form[..3],
        ),
        (&google, GOOGLE_TOKEN, google.google_code(), &form[..]),
    ] {
        let (id, secret) = r.client();
        let mut both: Vec<(&str, &str)> = form.to_vec();
        both[1] = ("code", &code);
        both.extend([
            ("client_id", id.as_str()),
            ("client_secret", secret.as_str()),
        ]);
        let res = r.post_form(url, &both, &Auth::Basic(&id, &secret)).await;
        assert_eq!(res.status(), 401, "{}: both styles at once", r.name);
        assert_eq!(body(&res)["error"], "invalid_client", "{}", r.name);
        assert_eq!(r.stats().code_exchanges, 0, "{}", r.name);
    }

    // The right style with a wrong secret is refused too.
    let res = google
        .post_form(GOOGLE_TOKEN, &form, &Auth::Post(&id, "wrong"))
        .await;
    assert_eq!(res.status(), 401);
    assert_eq!(body(&res)["error"], "invalid_client");
}

/// Two refreshes of one rotating grant by a client without a lock: each
/// reads the stored refresh token, sends it, and stores the answer. The
/// vendor yields around its token endpoint, so on one thread the second
/// read happens before the first refresh lands, and the second is refused.
#[tokio::test]
async fn refreshes_without_a_lock_race_even_on_one_thread() {
    let r = rig_mode(modes::oauth_pkce_rotating());
    let res = r.google_exchange(&r.google_code(), Some(VERIFIER)).await;
    let stored = std::sync::Mutex::new(body(&res)["refresh_token"].as_str().unwrap().to_owned());
    let refresh = || async {
        let token = stored.lock().unwrap().clone();
        let res = r.google_refresh(&token).await;
        if let Some(fresh) = body(&res)["refresh_token"].as_str() {
            *stored.lock().unwrap() = fresh.to_owned();
        }
        res.status().as_u16()
    };
    let (a, b) = tokio::join!(refresh(), refresh());
    let mut statuses = [a, b];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 400], "one refresh sent a spent token");
    let s = r.stats();
    assert_eq!((s.refreshes, s.refused_refreshes), (1, 1));
}

#[tokio::test]
async fn a_rotated_client_secret_is_invalid_client_while_grants_live_on() {
    const NOTION_REVOKE: &str = "https://api.notion.com/v1/oauth/revoke";
    // Basic style, with a retired client: code exchange, refresh and an
    // authenticated revocation are all refused with the secret Macro holds.
    let r = rig(modes::oauth_code().profile.retired_clients(1));
    let (id, secret) = r.client();
    let retired = r.secrets.clients.clone().unwrap().retired[0].clone();
    let retired_secret = retired.secret.clone().unwrap().0;
    let (access, refresh) = r.notion_tokens("alice").await;
    let pending = r.notion_code("alice");
    let before = r.stats();
    r.controls().rotate_client_secret();

    let res = r.notion_exchange(&pending).await;
    assert_eq!(res.status(), 401, "code exchange");
    assert_eq!(body(&res)["error"], "invalid_client");
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh.as_str()),
    ];
    for (client, client_secret) in [(&id, &secret), (&retired.id.0, &retired_secret)] {
        let res = r
            .post_form(NOTION_TOKEN, &form, &Auth::Basic(client, client_secret))
            .await;
        assert_eq!(res.status(), 401, "refresh as {client}");
        assert_eq!(body(&res)["error"], "invalid_client", "{client}");
    }
    let res = r
        .post_form(
            NOTION_REVOKE,
            &[("token", &refresh)],
            &Auth::Basic(&id, &secret),
        )
        .await;
    assert_eq!(res.status(), 401, "authenticated revocation");
    assert_eq!(body(&res)["error"], "invalid_client");

    assert_eq!(
        r.notion_me(&access).await.status(),
        200,
        "the grant lives on"
    );
    let after = r.stats();
    assert_eq!(
        (
            after.code_exchanges,
            after.refreshes,
            after.refused_refreshes,
            after.revocations,
            after.live_grants
        ),
        (
            before.code_exchanges,
            before.refreshes,
            before.refused_refreshes,
            before.revocations,
            before.live_grants
        ),
        "nothing was exchanged, refreshed, refused as a grant or revoked"
    );

    // Body style: a refresh is refused the same way, not as a dead grant.
    let g = rig_mode(modes::oauth_pkce_rotating());
    let res = g.google_exchange(&g.google_code(), Some(VERIFIER)).await;
    let tokens = body(&res);
    let access = tokens["access_token"].as_str().unwrap().to_owned();
    let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();
    g.controls().rotate_client_secret();
    let res = g.google_refresh(&refresh).await;
    assert_eq!(res.status(), 401);
    assert_eq!(body(&res)["error"], "invalid_client");
    assert_eq!(g.google_me(&access).await.status(), 200);
    let s = g.stats();
    assert_eq!((s.refreshes, s.refused_refreshes, s.live_grants), (0, 0, 1));

    // An app: the installing user's sign-in is refused; installation tokens
    // are minted with the app's key, not the client secret, and still are.
    let a = rig_mode(modes::app_install());
    let install = url_with(
        "https://github.com/apps/connector-test/installations/new",
        &[("state", "s1")],
    );
    let q = query(
        &a.vendor
            .browse(&install, &Consent::approve("alice"))
            .unwrap(),
    );
    a.controls().rotate_client_secret();
    let (id, secret) = a.client();
    let res = a
        .post_form(
            "https://github.com/login/oauth/access_token",
            &[("code", &q["code"])],
            &Auth::Basic(&id, &secret),
        )
        .await;
    assert_eq!(res.status(), 401, "the user's sign-in");
    assert_eq!(body(&res)["error"], "invalid_client");
    assert_eq!(mint(&a, &app_key_der(&a), "4200").await.status(), 201);
}

#[tokio::test]
async fn an_unknown_host_is_a_stray() {
    let r = rig_mode(modes::oauth_code());
    let req = http::Request::get("https://api.notion.so/v1/users/me")
        .body(Bytes::new())
        .unwrap();
    assert_eq!(r.vendor.send(req).await.err(), Some(Error::Unavailable));
    let strays = r.vendor.strays();
    assert_eq!(strays.len(), 1);
    assert_eq!(strays[0].url.host_str(), Some("api.notion.so"));
    assert_eq!(r.vendor.requests().len(), 1, "strays are requests too");
    for odd in [
        "http://api.notion.com/v1/users/me",
        "https://api.notion.com:8443/v1/users/me",
        "/v1/users/me",
    ] {
        let req = http::Request::get(odd).body(Bytes::new()).unwrap();
        assert_eq!(
            r.vendor.send(req).await.err(),
            Some(Error::Unavailable),
            "{odd}"
        );
    }
    assert_eq!(r.vendor.strays().len(), 4);
}

#[tokio::test]
async fn a_private_address_is_a_stray() {
    let r = rig_mode(modes::oauth_code());
    for url in crate::contracts::TransportEnv::private_addresses() {
        let req = http::Request::get(url.as_str()).body(Bytes::new()).unwrap();
        assert_eq!(
            r.vendor.send(req).await.err(),
            Some(Error::Unavailable),
            "{url}"
        );
        let req = http::Request::get(url.as_str()).body(Bytes::new()).unwrap();
        assert!(r.vendor.stream(req).await.is_err(), "{url}");
    }
    assert_eq!(
        r.vendor.strays().len(),
        2 * crate::contracts::TransportEnv::private_addresses().len()
    );
}

#[test]
#[should_panic(expected = "private or internal")]
fn a_profile_on_a_private_address_is_not_installed() {
    let site = Profile::site("inside").serve(
        &Url::parse("https://metadata.google.internal/x").unwrap(),
        200,
        &[],
        "",
    );
    rig(site);
}

#[tokio::test]
async fn an_expired_token_is_refused_by_the_api() {
    let r = rig_mode(modes::oauth_pkce_rotating());
    let res = r.google_exchange(&r.google_code(), Some(VERIFIER)).await;
    let access = body(&res)["access_token"].as_str().unwrap().to_owned();
    assert_eq!(r.google_me(&access).await.status(), 200);
    r.clock.advance(3599);
    assert_eq!(r.google_me(&access).await.status(), 200);
    r.clock.advance(1);
    let res = r.google_me(&access).await;
    assert_eq!(res.status(), 401);
    assert!(
        wire::header(
            &Seen {
                method: http::Method::GET,
                url: Url::parse("https://x.example.com").unwrap(),
                headers: res.headers().clone(),
                body: Bytes::new(),
            },
            "www-authenticate"
        )
        .is_some_and(|h| h.contains(r#"error="invalid_token""#))
    );
    assert_eq!(r.stats().refused_calls, 1);
}

#[tokio::test]
async fn a_revoked_token_is_refused_by_the_api() {
    let r = rig_mode(modes::oauth_code());
    let (access, refresh) = r.notion_tokens("alice").await;
    assert_eq!(r.notion_me(&access).await.status(), 200);
    r.controls().revoke("alice");
    assert_eq!(r.notion_me(&access).await.status(), 401);
    let (id, secret) = r.client();
    let res = r
        .post_form(
            NOTION_TOKEN,
            &[("grant_type", "refresh_token"), ("refresh_token", &refresh)],
            &Auth::Basic(&id, &secret),
        )
        .await;
    assert_eq!(body(&res)["error"], "invalid_grant");
}

#[tokio::test]
async fn a_missing_or_unknown_token_is_refused_by_the_api() {
    let r = rig_mode(modes::oauth_code());
    let res = r.get(NOTION_ME, &[("notion-version", "2022-06-28")]).await;
    assert_eq!(res.status(), 401);
    assert_eq!(r.notion_me("made-up").await.status(), 401);
    assert_eq!(r.stats().refused_calls, 2);
}

#[tokio::test]
async fn a_missing_required_header_is_refused() {
    let r = rig_mode(modes::oauth_code());
    let (access, _) = r.notion_tokens("alice").await;
    let res = r
        .get(NOTION_ME, &[("authorization", &bearer(&access))])
        .await;
    assert_eq!(res.status(), 400);
    assert_eq!(body(&res)["header"], "Notion-Version");
    let res = r
        .get(
            NOTION_ME,
            &[
                ("authorization", &bearer(&access)),
                ("notion-version", "2021-01-01"),
            ],
        )
        .await;
    assert_eq!(res.status(), 400);
    let s = r.stats();
    assert_eq!((s.api_calls, s.refused_calls), (0, 2));
}

#[tokio::test]
async fn a_shop_token_is_refused_on_another_shop() {
    let r = rig_mode(modes::shop_scoped());
    let (id, secret) = r.client();
    let url = url_with(
        "https://alice-shop.myshopify.com/admin/oauth/authorize",
        &[
            ("response_type", "code"),
            ("client_id", &id),
            ("redirect_uri", REDIRECT),
            ("state", "s1"),
            ("scope", "read_orders"),
        ],
    );
    assert_eq!(
        r.vendor.browse(&url, &Consent::approve("bob")),
        Err(Refusal::UnknownAccount),
        "bob doesn't own alice's shop"
    );
    let code = query(&r.vendor.browse(&url, &Consent::approve("alice")).unwrap())["code"].clone();
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", REDIRECT),
    ];
    let res = r
        .post_form(
            "https://alice-shop.myshopify.com/admin/oauth/access_token",
            &form,
            &Auth::Post(&id, &secret),
        )
        .await;
    let token = body(&res)["access_token"].as_str().unwrap().to_owned();
    for (shop, status) in [("alice-shop", 200), ("bob-shop", 401)] {
        let res = r
            .get(
                &format!("https://{shop}.myshopify.com/admin/api/2025-10/shop.json"),
                &[("x-shopify-access-token", &token)],
            )
            .await;
        assert_eq!(res.status(), status, "{shop}");
    }
    let req = http::Request::get("https://carol-shop.myshopify.com/admin/api/2025-10/shop.json")
        .body(Bytes::new())
        .unwrap();
    assert!(
        r.vendor.send(req).await.is_err(),
        "a shop nobody has is a stray"
    );
}

#[tokio::test]
async fn a_slack_dead_token_is_200_ok_false() {
    let r = rig_mode(modes::nested_token());
    let res = r
        .bearer_get("https://slack.com/api/auth.test", "made-up")
        .await;
    assert_eq!(res.status(), 200);
    assert_eq!(body(&res), json!({ "ok": false, "error": "invalid_auth" }));
}

#[tokio::test]
async fn a_wrong_api_key_is_refused() {
    let r = rig_mode(modes::api_key());
    let key = r.vendor.typed("api_key", "alice", "api_key").unwrap();
    let profile = "https://api.sendgrid.com/v3/user/profile";
    assert_eq!(r.bearer_get(profile, &key).await.status(), 200);
    assert_eq!(
        r.bearer_get(profile, &format!("{key}x")).await.status(),
        401
    );
    r.controls().revoke("alice");
    assert_eq!(
        r.bearer_get(profile, &key).await.status(),
        401,
        "a revoked key dies"
    );
    let fresh = r.vendor.typed("api_key", "alice", "api_key").unwrap();
    assert_ne!(fresh, key);
    assert_eq!(r.bearer_get(profile, &fresh).await.status(), 200);
}

#[tokio::test]
async fn a_wrong_basic_password_is_refused() {
    let r = rig_mode(modes::basic());
    let password = r.vendor.typed("basic", "alice", "password").unwrap();
    for (user, pass, status) in [
        ("alice", password.as_str(), 200),
        ("alice", "guess", 401),
        ("bob", password.as_str(), 401),
    ] {
        let auth = format!("Basic {}", STANDARD.encode(format!("{user}:{pass}")));
        let res = r
            .get(
                "https://api.twilio.com/2010-04-01/Accounts.json",
                &[("authorization", &auth)],
            )
            .await;
        assert_eq!(res.status(), status, "{user}:{pass}");
    }
}

#[tokio::test]
async fn client_credentials_with_a_wrong_secret_are_refused() {
    let r = rig_mode(modes::client_credentials());
    let id = r
        .vendor
        .typed("client_credentials", "alice", "client_id")
        .unwrap();
    let secret = r
        .vendor
        .typed("client_credentials", "alice", "client_secret")
        .unwrap();
    let token_url = "https://auth.cc.example.com/oauth/token";
    let form = [("grant_type", "client_credentials")];
    let res = r
        .post_form(token_url, &form, &Auth::Basic(&id, "wrong"))
        .await;
    assert_eq!(res.status(), 401);
    assert_eq!(body(&res)["error"], "invalid_client");
    let res = r
        .post_form(token_url, &form, &Auth::Post(&id, &secret))
        .await;
    assert_eq!(res.status(), 401, "the wrong style");
    let res = r
        .post_form(token_url, &form, &Auth::Basic(&id, &secret))
        .await;
    assert_eq!(res.status(), 200);
}

#[tokio::test]
async fn a_github_jwt_signed_by_the_wrong_key_is_refused() {
    let r = rig_mode(modes::app_install());
    let back = r
        .vendor
        .browse(
            &url_with(
                "https://github.com/apps/connector-test/installations/new",
                &[("state", "s1")],
            ),
            &Consent::approve("alice"),
        )
        .unwrap();
    let id = query(&back)["installation_id"].clone();
    let url = format!("https://api.github.com/app/installations/{id}/access_tokens");
    let wrong = jwt(app::UNTRUSTED_KEY_DER, profile::APP_ID, T0 - 60, T0 + 540);
    let res = r
        .post_json(&url, &[("authorization", &bearer(&wrong))], &json!({}))
        .await;
    assert_eq!(res.status(), 401);
    let right = jwt(&app_key_der(&r), profile::APP_ID, T0 - 60, T0 + 540);
    let res = r
        .post_json(&url, &[("authorization", &bearer(&right))], &json!({}))
        .await;
    assert_eq!(res.status(), 201);
    let other_app = jwt(&app_key_der(&r), "1", T0 - 60, T0 + 540);
    let res = r
        .post_json(&url, &[("authorization", &bearer(&other_app))], &json!({}))
        .await;
    assert_eq!(res.status(), 401, "iss must be the app");
    assert_eq!(r.stats().refused_refreshes, 2);
}

#[tokio::test]
async fn an_expired_github_jwt_is_refused() {
    let r = rig_mode(modes::app_install());
    r.vendor
        .browse(
            &url_with(
                "https://github.com/apps/connector-test/installations/new",
                &[("state", "s1")],
            ),
            &Consent::approve("alice"),
        )
        .unwrap();
    let url = "https://api.github.com/app/installations/4200/access_tokens";
    let key = app_key_der(&r);
    for (iat, exp, why) in [
        (T0 - 700, T0 - 100, "expired"),
        (T0 - 60, T0, "expires now"),
        (T0, T0 + 3600, "lives too long"),
        (T0 + 120, T0 + 500, "issued in the future"),
    ] {
        let token = jwt(&key, profile::APP_ID, iat, exp);
        let res = r
            .post_json(url, &[("authorization", &bearer(&token))], &json!({}))
            .await;
        assert_eq!(res.status(), 401, "{why}");
    }
}

#[test]
fn a_cimd_document_without_the_redirect_uri_is_refused() {
    let r = rig_mode(modes::mcp_cimd());
    let issuer = "https://auth.mcp.cimd.example.com";
    let url = mcp_authorize(issuer, CIMD_URL, &[("resource", modes::MCP_CIMD_SERVER)]);
    assert_eq!(
        r.vendor.browse(&url, &Consent::approve("alice")),
        Err(Refusal::UnknownClient),
        "no fetcher set: unknown"
    );
    serve_cimd(
        &r,
        cimd_document(&["https://elsewhere.example.com/cb"], "none"),
    );
    assert_eq!(
        r.vendor.browse(&url, &Consent::approve("alice")),
        Err(Refusal::RedirectUriMismatch)
    );
    serve_cimd(&r, cimd_document(&[REDIRECT], "client_secret_basic"));
    assert!(matches!(
        r.vendor.browse(&url, &Consent::approve("alice")),
        Err(Refusal::BadRequest(_))
    ));
    assert_eq!(r.stats().metadata_fetches, 2);
}

#[tokio::test]
async fn dcr_on_a_cimd_only_server_is_refused() {
    let r = rig_mode(modes::mcp_cimd());
    let res = r
        .post_json(
            "https://auth.mcp.cimd.example.com/register",
            &[],
            &json!({ "redirect_uris": [REDIRECT], "token_endpoint_auth_method": "none" }),
        )
        .await;
    assert_eq!(res.status(), 404);
    let meta = r
        .get(
            "https://auth.mcp.cimd.example.com/.well-known/oauth-authorization-server",
            &[],
        )
        .await;
    assert!(body(&meta).get("registration_endpoint").is_none());
    assert_eq!(r.stats().registrations, 0);
}

#[tokio::test]
async fn mcp_requires_the_resource_everywhere() {
    let r = rig_mode(modes::mcp_dcr());
    let issuer = "https://auth.mcp.dcr.example.com";
    let reg = r
        .post_json(
            &format!("{issuer}/register"),
            &[],
            &json!({ "redirect_uris": [REDIRECT], "token_endpoint_auth_method": "none" }),
        )
        .await;
    let client = body(&reg)["client_id"].as_str().unwrap().to_owned();
    // Authorize without, or with another, resource: the callback says invalid_target.
    for extra in [
        vec![],
        vec![("resource", "https://mcp.dcr.example.com/other")],
    ] {
        let back = r
            .vendor
            .browse(
                &mcp_authorize(issuer, &client, &extra),
                &Consent::approve("alice"),
            )
            .unwrap();
        assert_eq!(query(&back)["error"], "invalid_target");
        assert_eq!(query(&back)["iss"], issuer);
    }
    let back = r
        .vendor
        .browse(
            &mcp_authorize(issuer, &client, &[("resource", modes::MCP_DCR_SERVER)]),
            &Consent::approve("alice"),
        )
        .unwrap();
    let code = query(&back)["code"].clone();
    let res = r
        .post_form(
            &format!("{issuer}/token"),
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", REDIRECT),
                ("code_verifier", VERIFIER),
            ],
            &Auth::Public(&client),
        )
        .await;
    assert_eq!(res.status(), 400);
    assert_eq!(body(&res)["error"], "invalid_target");
}

// =====================================================================
// Each profile by hand
// =====================================================================

#[tokio::test]
async fn oauth_code_by_hand() {
    let r = rig_mode(modes::oauth_code());
    let (id, secret) = r.client();
    let back = r
        .vendor
        .browse(&r.notion_authorize(&[]), &Consent::approve("alice"))
        .unwrap();
    let q = query(&back);
    assert_eq!(q["state"], "s1");
    assert_eq!(back.as_str().split('?').next(), Some(REDIRECT));
    let res = r
        .post_form(
            NOTION_TOKEN,
            &[
                ("grant_type", "authorization_code"),
                ("code", &q["code"]),
                ("redirect_uri", REDIRECT),
            ],
            &Auth::Basic(&id, &secret),
        )
        .await;
    let b = body(&res);
    assert_eq!(b["token_type"], "bearer");
    assert!(
        b.get("expires_in").is_none(),
        "Notion-like tokens never expire"
    );
    let access = b["access_token"].as_str().unwrap().to_owned();
    let refresh = b["refresh_token"].as_str().unwrap().to_owned();

    let me = r.notion_me(&access).await;
    assert_eq!(
        body(&me),
        json!({ "bot": {
            "owner": { "user": { "id": "alice" } },
            "workspace_name": "Alice",
            "workspace_id": "alice-workspace-id",
        }})
    );

    // Reusable refresh tokens work twice.
    for _ in 0..2 {
        let res = r
            .post_form(
                NOTION_TOKEN,
                &[("grant_type", "refresh_token"), ("refresh_token", &refresh)],
                &Auth::Basic(&id, &secret),
            )
            .await;
        assert_eq!(res.status(), 200);
        assert!(body(&res).get("refresh_token").is_none(), "not rotated");
    }

    // Revoking the refresh token ends the access tokens too.
    let res = r
        .post_form(
            "https://api.notion.com/v1/oauth/revoke",
            &[("token", &refresh), ("token_type_hint", "refresh_token")],
            &Auth::Basic(&id, &secret),
        )
        .await;
    assert_eq!(res.status(), 200);
    assert_eq!(r.notion_me(&access).await.status(), 401);
    let s = r.stats();
    assert_eq!(
        (
            s.authorizations,
            s.code_exchanges,
            s.refreshes,
            s.revocations,
            s.api_calls,
            s.live_grants
        ),
        (1, 1, 2, 1, 1, 0)
    );
    for secret in [&access, &refresh, &q["code"], &secret] {
        assert_eq!(r.canaries.found_in(secret), vec![secret.clone()]);
    }
}

#[tokio::test]
async fn oauth_pkce_rotating_by_hand() {
    let r = rig_mode(modes::oauth_pkce_rotating());
    let res = r.google_exchange(&r.google_code(), Some(VERIFIER)).await;
    let b = body(&res);
    assert_eq!(b["expires_in"], 3600);
    assert_eq!(b["scope"], "openid email");
    let access = b["access_token"].as_str().unwrap().to_owned();
    let refresh = b["refresh_token"].as_str().unwrap().to_owned();

    let me = r
        .get(
            "https://www.googleapis.com/oauth2/v3/userinfo",
            &[("authorization", &bearer(&access))],
        )
        .await;
    assert_eq!(
        body(&me),
        json!({ "sub": "alice", "email": "alice@example.com" })
    );
    let gmail = r
        .get(
            "https://gmail.googleapis.com/gmail/v1/users/me/messages?q=x",
            &[("authorization", &bearer(&access))],
        )
        .await;
    assert_eq!(body(&gmail)["path"], "/gmail/v1/users/me/messages");

    r.controls().expire_tokens();
    let res = r.google_refresh(&refresh).await;
    let fresh = body(&res);
    let access2 = fresh["access_token"].as_str().unwrap().to_owned();
    let refresh2 = fresh["refresh_token"].as_str().unwrap().to_owned();
    assert_eq!(r.google_me(&access).await.status(), 401, "expired");
    assert_eq!(r.google_me(&access2).await.status(), 200);
    assert_eq!(r.stats().refreshes, 1, "exactly one refresh");

    // Rotation can be switched off: the next refresh token is reused.
    r.controls().set_rotation(false);
    let res = r.google_refresh(&refresh2).await;
    assert!(body(&res).get("refresh_token").is_none());
    assert_eq!(r.google_refresh(&refresh2).await.status(), 200);

    let res = r
        .post_form(
            "https://oauth2.googleapis.com/revoke",
            &[("token", &access2)],
            &Auth::Nothing,
        )
        .await;
    assert_eq!(res.status(), 200);
    assert_eq!(r.google_me(&access2).await.status(), 401);
    assert_eq!(r.google_refresh(&refresh2).await.status(), 400);
    let s = r.stats();
    assert_eq!((s.revocations, s.live_grants), (1, 0));
}

#[tokio::test]
async fn shop_scoped_by_hand() {
    let r = rig_mode(modes::shop_scoped());
    assert_eq!(
        r.vendor.typed("shop_scoped", "alice", "shop").as_deref(),
        Some("alice-shop")
    );
    let (id, secret) = r.client();
    let url = url_with(
        "https://bob-shop.myshopify.com/admin/oauth/authorize",
        &[
            ("response_type", "code"),
            ("client_id", &id),
            ("redirect_uri", REDIRECT),
            ("state", "s1"),
            ("scope", "read_orders"),
        ],
    );
    let code = query(&r.vendor.browse(&url, &Consent::approve("bob")).unwrap())["code"].clone();
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", REDIRECT),
    ];
    let wrong_shop = r
        .post_form(
            "https://alice-shop.myshopify.com/admin/oauth/access_token",
            &form,
            &Auth::Post(&id, &secret),
        )
        .await;
    assert_eq!(
        body(&wrong_shop)["error"],
        "invalid_grant",
        "a code works only at its shop"
    );
    let code = query(&r.vendor.browse(&url, &Consent::approve("bob")).unwrap())["code"].clone();
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", REDIRECT),
    ];
    let res = r
        .post_form(
            "https://bob-shop.myshopify.com/admin/oauth/access_token",
            &form,
            &Auth::Post(&id, &secret),
        )
        .await;
    let b = body(&res);
    assert_eq!(b["scope"], "read_orders");
    assert!(b.get("refresh_token").is_none() && b.get("expires_in").is_none());
    let token = b["access_token"].as_str().unwrap();
    let shop = r
        .get(
            "https://bob-shop.myshopify.com/admin/api/2025-10/shop.json",
            &[("x-shopify-access-token", token)],
        )
        .await;
    assert_eq!(
        body(&shop),
        json!({ "shop": { "id": "bob", "name": "Bob" } })
    );
    let outside = r
        .get(
            "https://bob-shop.myshopify.com/admin/oauth/access_scopes.json",
            &[("x-shopify-access-token", token)],
        )
        .await;
    assert_eq!(outside.status(), 404, "outside the base path");
}

#[tokio::test]
async fn nested_token_by_hand() {
    let r = rig_mode(modes::nested_token());
    let (id, secret) = r.client();
    let url = url_with(
        "https://slack.com/oauth/v2/authorize",
        &[
            ("response_type", "code"),
            ("client_id", &id),
            ("redirect_uri", REDIRECT),
            ("state", "s1"),
            ("user_scope", "search:read,channels:history"),
        ],
    );
    let code = query(&r.vendor.browse(&url, &Consent::approve("alice")).unwrap())["code"].clone();
    let res = r
        .post_form(
            "https://slack.com/api/oauth.v2.access",
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", REDIRECT),
            ],
            &Auth::Basic(&id, &secret),
        )
        .await;
    let b = body(&res);
    assert_eq!(b["ok"], true);
    assert!(b.get("access_token").is_none(), "no bot token at the top");
    assert_eq!(b["team"]["id"], "alice-team-id");
    let token = b["authed_user"]["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let test = r
        .get(
            "https://slack.com/api/auth.test",
            &[("authorization", &bearer(&token))],
        )
        .await;
    assert_eq!(
        body(&test),
        json!({ "ok": true, "user_id": "alice", "team": "Alice" })
    );
    // A token error at the token endpoint is 200 ok:false too.
    let res = r
        .post_form(
            "https://slack.com/api/oauth.v2.access",
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", REDIRECT),
            ],
            &Auth::Basic(&id, &secret),
        )
        .await;
    assert_eq!(res.status(), 200);
    assert_eq!(body(&res)["ok"], false);
    // auth.revoke takes the token as a Bearer.
    let rev = r
        .post_form("https://slack.com/api/auth.revoke", &[], &Auth::Nothing)
        .await;
    assert_eq!(body(&rev)["ok"], false, "no token");
    let req = http::Request::post("https://slack.com/api/auth.revoke")
        .header("authorization", bearer(&token))
        .body(Bytes::new())
        .unwrap();
    assert_eq!(
        body(&r.send(req).await),
        json!({ "ok": true, "revoked": true })
    );
    let dead = r
        .get(
            "https://slack.com/api/auth.test",
            &[("authorization", &bearer(&token))],
        )
        .await;
    assert_eq!(
        body(&dead),
        json!({ "ok": false, "error": "token_revoked" })
    );
}

#[tokio::test]
async fn app_install_by_hand() {
    let r = rig_mode(modes::app_install());
    assert_eq!(r.secrets.keys[APP_ID_KEY].0, profile::APP_ID);
    let pem = r.secrets.keys[APP_PRIVATE_KEY].0.clone();
    assert!(pem.starts_with("-----BEGIN RSA"));
    assert_eq!(
        r.canaries.found_in(&pem),
        vec![pem.clone()],
        "the key is registered"
    );

    let install = url_with(
        "https://github.com/apps/connector-test/installations/new",
        &[("state", "s1")],
    );
    let back = r
        .vendor
        .browse(&install, &Consent::approve("alice"))
        .unwrap();
    let q = query(&back);
    assert_eq!(back.as_str().split('?').next(), Some(REDIRECT));
    assert_eq!(
        (
            q["installation_id"].as_str(),
            q["setup_action"].as_str(),
            q["state"].as_str()
        ),
        ("4200", "install", "s1")
    );

    // The ownership check: the install's code, then the user's installations.
    let (id, secret) = r.client();
    let res = r
        .post_form(
            "https://github.com/login/oauth/access_token",
            &[("code", &q["code"])],
            &Auth::Basic(&id, &secret),
        )
        .await;
    let user = body(&res)["access_token"].as_str().unwrap().to_owned();
    let list = r
        .get(
            "https://api.github.com/user/installations",
            &[("authorization", &bearer(&user))],
        )
        .await;
    assert_eq!(body(&list)["installations"][0]["id"], 4200);

    let key = app_key_der(&r);
    let res = mint(&r, &key, "4200").await;
    assert_eq!(res.status(), 201);
    let b = body(&res);
    assert_eq!(b["expires_at"], "2026-12-06T01:00:00Z");
    let token = b["token"].as_str().unwrap().to_owned();
    let identify = "https://api.github.com/installation/repositories?per_page=1";
    let repos = r.get(identify, &[("authorization", &bearer(&token))]).await;
    assert_eq!(
        body(&repos),
        json!({ "repositories": [{ "owner": { "id": "alice", "login": "Alice" } }] })
    );
    assert_eq!(
        r.get(identify, &[("authorization", &bearer(&user))])
            .await
            .status(),
        401,
        "a user token is not an installation token"
    );

    r.clock.advance(3600);
    assert_eq!(
        r.get(identify, &[("authorization", &bearer(&token))])
            .await
            .status(),
        401
    );
    assert_eq!(mint(&r, &key, "4200").await.status(), 201);
    assert_eq!(r.stats().refreshes, 1, "the second token is a refresh");
    assert_eq!(
        mint(&r, &key, "4201").await.status(),
        404,
        "bob never installed"
    );
    r.controls().revoke("alice");
    assert_eq!(mint(&r, &key, "4200").await.status(), 404, "uninstalled");
}

#[tokio::test]
async fn api_key_by_hand() {
    let r = rig_mode(modes::api_key());
    assert!(r.secrets.clients.is_none());
    let key = r.vendor.typed("api_key", "bob", "api_key").unwrap();
    assert_eq!(r.canaries.found_in(&key), vec![key.clone()]);
    let res = r
        .get(
            "https://api.sendgrid.com/v3/user/profile",
            &[("authorization", &bearer(&key))],
        )
        .await;
    assert_eq!(
        body(&res),
        json!({ "username": "bob", "first_name": "Bob" })
    );
}

#[tokio::test]
async fn basic_by_hand() {
    let r = rig_mode(modes::basic());
    let user = r.vendor.typed("basic", "alice", "username").unwrap();
    let pass = r.vendor.typed("basic", "alice", "password").unwrap();
    assert_eq!(user, "alice");
    let auth = format!("Basic {}", STANDARD.encode(format!("{user}:{pass}")));
    let res = r
        .get(
            "https://api.twilio.com/2010-04-01/Accounts.json",
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(
        body(&res),
        json!({ "accounts": [{ "sid": "alice", "friendly_name": "Alice" }] })
    );
}

#[tokio::test]
async fn client_credentials_by_hand() {
    let r = rig_mode(modes::client_credentials());
    let id = r
        .vendor
        .typed("client_credentials", "alice", "client_id")
        .unwrap();
    let secret = r
        .vendor
        .typed("client_credentials", "alice", "client_secret")
        .unwrap();
    assert_eq!(id, "alice-client-id");
    let token_url = "https://auth.cc.example.com/oauth/token";
    let form = [("grant_type", "client_credentials")];
    let me = "https://api.cc.example.com/v1/me";
    let b = body(
        &r.post_form(token_url, &form, &Auth::Basic(&id, &secret))
            .await,
    );
    assert_eq!(b["expires_in"], 3600);
    let token = b["access_token"].as_str().unwrap().to_owned();
    assert_eq!(
        body(&r.bearer_get(me, &token).await),
        json!({ "id": "alice", "name": "Alice" })
    );
    r.clock.advance(3600);
    assert_eq!(r.bearer_get(me, &token).await.status(), 401);
    let again = body(
        &r.post_form(token_url, &form, &Auth::Basic(&id, &secret))
            .await,
    );
    let again = again["access_token"].as_str().unwrap();
    assert_eq!(r.bearer_get(me, again).await.status(), 200);
    assert_eq!(r.stats().refreshes, 1, "the re-mint is the one refresh");
    r.controls().revoke("alice");
    let res = r
        .post_form(token_url, &form, &Auth::Basic(&id, &secret))
        .await;
    assert_eq!(res.status(), 401, "a revoked client is refused");
}

#[tokio::test]
async fn mcp_cimd_by_hand() {
    let rig = rig_mode(modes::mcp_cimd());
    let r = &rig;
    assert_eq!(r.name, "mcp.cimd.example.com");
    assert!(r.secrets.clients.is_none() && r.secrets.keys.is_empty());
    let server = modes::MCP_CIMD_SERVER;
    let issuer = "https://auth.mcp.cimd.example.com";
    let metadata = "https://mcp.cimd.example.com/.well-known/oauth-protected-resource/mcp";

    // The probe.
    let probe = r.post_json(server, &[], &rpc("server/discover")).await;
    assert_eq!(probe.status(), 401);
    assert_eq!(
        probe.headers()["www-authenticate"],
        format!(r#"Bearer resource_metadata="{metadata}", scope="mcp:read""#).as_str()
    );
    // Discovery.
    let prm = body(&r.get(metadata, &[]).await);
    assert_eq!(prm["resource"], server);
    assert_eq!(prm["authorization_servers"], json!([issuer]));
    assert_eq!(
        r.get(
            "https://mcp.cimd.example.com/.well-known/oauth-protected-resource",
            &[]
        )
        .await
        .status(),
        404,
        "only at the path-inserted URL"
    );
    let asm = body(
        &r.get(
            &format!("{issuer}/.well-known/oauth-authorization-server"),
            &[],
        )
        .await,
    );
    assert_eq!(asm["issuer"], issuer);
    assert_eq!(asm["client_id_metadata_document_supported"], true);
    assert_eq!(asm["code_challenge_methods_supported"], json!(["S256"]));

    // Authorize with the service's metadata document.
    serve_cimd(r, cimd_document(&[REDIRECT], "none"));
    let back = r
        .vendor
        .browse(
            &mcp_authorize(issuer, CIMD_URL, &[("resource", server)]),
            &Consent::approve("alice"),
        )
        .unwrap();
    let q = query(&back);
    assert_eq!((q["state"].as_str(), q["iss"].as_str()), ("s1", issuer));
    assert_eq!(r.stats().metadata_fetches, 1);

    let token_url = format!("{issuer}/token");
    let res = r
        .post_form(
            &token_url,
            &[
                ("grant_type", "authorization_code"),
                ("code", &q["code"]),
                ("redirect_uri", REDIRECT),
                ("code_verifier", VERIFIER),
                ("resource", server),
            ],
            &Auth::Public(CIMD_URL),
        )
        .await;
    let b = body(&res);
    let access = b["access_token"].as_str().unwrap().to_owned();
    let refresh = b["refresh_token"].as_str().unwrap().to_owned();
    let call = |t: &str, m: &str| {
        let auth = bearer(t);
        let req = rpc(m);
        async move { r.post_json(server, &[("authorization", &auth)], &req).await }
    };
    let res = call(&access, "tools/list").await;
    assert_eq!(res.status(), 200);
    assert_eq!(body(&res)["result"]["tools"][0]["name"], "echo");
    assert_eq!(body(&call(&access, "nope").await)["error"]["code"], -32601);

    // Rotating refresh, bound to the resource.
    let refresh_with = |rt: &str, resource: Option<&str>| {
        let mut form = vec![
            ("grant_type".to_owned(), "refresh_token".to_owned()),
            ("refresh_token".to_owned(), rt.to_owned()),
        ];
        form.extend(resource.map(|res| ("resource".to_owned(), res.to_owned())));
        let token_url = token_url.clone();
        async move {
            let form: Vec<(&str, &str)> =
                form.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            r.post_form(&token_url, &form, &Auth::Public(CIMD_URL))
                .await
        }
    };
    let no_resource = refresh_with(&refresh, None).await;
    assert_eq!(body(&no_resource)["error"], "invalid_target");
    let fresh = body(&refresh_with(&refresh, Some(server)).await);
    let refresh2 = fresh["refresh_token"].as_str().unwrap().to_owned();
    assert_eq!(
        body(&refresh_with(&refresh, Some(server)).await)["error"],
        "invalid_grant",
        "spent"
    );

    // Revocation ends the grant.
    let res = r
        .post_form(
            &format!("{issuer}/revoke"),
            &[("token", &refresh2), ("token_type_hint", "refresh_token")],
            &Auth::Public(CIMD_URL),
        )
        .await;
    assert_eq!(res.status(), 200);
    let dead = call(&access, "tools/list").await;
    assert_eq!(dead.status(), 401);
    assert!(
        dead.headers()["www-authenticate"]
            .to_str()
            .unwrap()
            .contains(r#"error="invalid_token""#)
    );
}

#[tokio::test]
async fn mcp_dcr_by_hand() {
    let r = rig_mode(modes::mcp_dcr());
    let server = modes::MCP_DCR_SERVER;
    let issuer = "https://auth.mcp.dcr.example.com";
    let asm = body(
        &r.get(
            &format!("{issuer}/.well-known/oauth-authorization-server"),
            &[],
        )
        .await,
    );
    assert_eq!(asm["registration_endpoint"], format!("{issuer}/register"));
    assert!(asm.get("client_id_metadata_document_supported").is_none());

    let bad = r
        .post_json(
            &format!("{issuer}/register"),
            &[],
            &json!({ "redirect_uris": ["http://connect.macro.com/cb"] }),
        )
        .await;
    assert_eq!(body(&bad)["error"], "invalid_redirect_uri");
    let reg = r
        .post_json(
            &format!("{issuer}/register"),
            &[],
            &json!({
                "client_name": "Macro",
                "redirect_uris": [REDIRECT],
                "grant_types": ["authorization_code", "refresh_token"],
                "token_endpoint_auth_method": "client_secret_basic",
                "application_type": "web",
            }),
        )
        .await;
    assert_eq!(reg.status(), 201);
    let reg = body(&reg);
    let id = reg["client_id"].as_str().unwrap().to_owned();
    let secret = reg["client_secret"].as_str().unwrap().to_owned();
    assert_eq!(r.stats().registrations, 1);

    // A metadata-document client isn't taken here.
    serve_cimd(&r, cimd_document(&[REDIRECT], "none"));
    assert_eq!(
        r.vendor.browse(
            &mcp_authorize(issuer, CIMD_URL, &[("resource", server)]),
            &Consent::approve("alice")
        ),
        Err(Refusal::UnknownClient)
    );

    let back = r
        .vendor
        .browse(
            &mcp_authorize(issuer, &id, &[("resource", server)]),
            &Consent::ApproveScopes {
                account: "alice".into(),
                scopes: vec!["mcp:read".into()],
            },
        )
        .unwrap();
    let code = query(&back)["code"].clone();
    let res = r
        .post_form(
            &format!("{issuer}/token"),
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", REDIRECT),
                ("code_verifier", VERIFIER),
                ("resource", server),
            ],
            &Auth::Basic(&id, &secret),
        )
        .await;
    let b = body(&res);
    assert_eq!(b["scope"], "mcp:read");
    let access = b["access_token"].as_str().unwrap().to_owned();
    let res = r
        .post_json(
            server,
            &[("authorization", &bearer(&access))],
            &rpc("server/discover"),
        )
        .await;
    assert_eq!(
        body(&res)["result"]["serverInfo"]["name"],
        "mcp.dcr.example.com"
    );

    r.controls()
        .misbehave(Misbehave::InsufficientScope(vec!["mcp:write".into()]));
    let res = r
        .post_json(
            server,
            &[("authorization", &bearer(&access))],
            &rpc("tools/call"),
        )
        .await;
    assert_eq!(res.status(), 403);
    assert_eq!(
        res.headers()["www-authenticate"],
        r#"Bearer error="insufficient_scope", scope="mcp:write", resource_metadata="https://mcp.dcr.example.com/.well-known/oauth-protected-resource/mcp""#.to_string()
        .as_str()
    );
}

#[tokio::test]
async fn retired_clients_still_refresh_their_grants() {
    let profile = modes::oauth_code().profile.retired_clients(1);
    let r = rig(profile);
    let clients = r.secrets.clients.clone().unwrap();
    assert_eq!(clients.current.id.0, "oauth_code-client");
    assert_eq!(clients.retired[0].id.0, "oauth_code-retired-1");
    let old = &clients.retired[0];
    let old_secret = old.secret.as_ref().unwrap().0.clone();
    let url = r.notion_authorize(&[("client_id", &old.id.0)]);
    let code = query(&r.vendor.browse(&url, &Consent::approve("alice")).unwrap())["code"].clone();
    let res = r
        .post_form(
            NOTION_TOKEN,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", REDIRECT),
            ],
            &Auth::Basic(&old.id.0, &old_secret),
        )
        .await;
    let refresh = body(&res)["refresh_token"].as_str().unwrap().to_owned();
    let (id, secret) = r.client();
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh.as_str()),
    ];
    let with_current = r
        .post_form(NOTION_TOKEN, &form, &Auth::Basic(&id, &secret))
        .await;
    assert_eq!(
        body(&with_current)["error"],
        "invalid_grant",
        "only the issuing client"
    );
    let with_old = r
        .post_form(NOTION_TOKEN, &form, &Auth::Basic(&old.id.0, &old_secret))
        .await;
    assert_eq!(with_old.status(), 200);
}

// =====================================================================
// Controls
// =====================================================================

#[tokio::test]
async fn misbehaviour_answers_until_behave() {
    let r = rig_mode(modes::oauth_code());
    let (access, _) = r.notion_tokens("alice").await;
    let cases = [
        (
            Misbehave::SlackOkFalse("ratelimited".into()),
            200,
            json!({ "ok": false, "error": "ratelimited" }),
        ),
        (Misbehave::GoogleRateLimit, 403, json!("rateLimitExceeded")),
        (
            Misbehave::TooManyRequests {
                retry_after_secs: 7,
            },
            429,
            json!({ "error": "rate_limited" }),
        ),
        (
            Misbehave::Unauthorized,
            401,
            json!({ "error": "invalid_token" }),
        ),
    ];
    for (m, status, want) in cases {
        r.controls().misbehave(m.clone());
        let res = r.notion_me(&access).await;
        assert_eq!(res.status(), status, "{m:?}");
        match m {
            Misbehave::GoogleRateLimit => {
                assert_eq!(body(&res)["error"]["errors"][0]["reason"], want);
            }
            Misbehave::TooManyRequests { .. } => {
                assert_eq!(res.headers()["retry-after"], "7");
                assert_eq!(body(&res), want);
            }
            _ => assert_eq!(body(&res), want),
        }
    }
    r.controls().behave();
    assert_eq!(r.notion_me(&access).await.status(), 200);
}

#[tokio::test]
async fn a_vendor_goes_down_and_comes_back() {
    let r = rig_mode(modes::oauth_code());
    let (access, _) = r.notion_tokens("alice").await;
    r.controls().down(Down::Refused);
    let req = http::Request::get(NOTION_ME).body(Bytes::new()).unwrap();
    assert_eq!(r.vendor.send(req).await.err(), Some(Error::Unavailable));
    assert!(r.vendor.strays().is_empty(), "down is not a stray");
    assert!(matches!(
        r.vendor
            .browse(&r.notion_authorize(&[]), &Consent::approve("alice")),
        Err(Refusal::BadRequest(_))
    ));
    r.controls().down(Down::Unavailable503);
    assert_eq!(r.notion_me(&access).await.status(), 503);
    r.controls().up();
    assert_eq!(r.notion_me(&access).await.status(), 200);
}

async fn streamed(r: &Rig, key: &str, size: usize) -> http::Response<Body> {
    let req = http::Request::get(format!("https://api.sendgrid.com/v3/messages?size={size}"))
        .header("authorization", bearer(key))
        .body(Bytes::new())
        .unwrap();
    r.vendor.stream(req).await.unwrap()
}

#[tokio::test]
async fn streamed_bodies_arrive_whole_or_in_chunks() {
    let r = rig_mode(modes::api_key());
    let key = r.vendor.typed("api_key", "alice", "api_key").unwrap();
    let whole = streamed(&r, &key, 100)
        .await
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    assert_eq!(whole.len(), 100);
    r.controls().stream(StreamMode::Chunks(30));
    let mut body = streamed(&r, &key, 100).await.into_body();
    let mut sizes = Vec::new();
    while let Some(frame) = body.frame().await {
        sizes.push(frame.unwrap().into_data().unwrap().len());
    }
    assert_eq!(sizes, vec![30, 30, 30, 10]);
    // `send` always buffers.
    let req = http::Request::get("https://api.sendgrid.com/v3/messages?size=100")
        .header("authorization", bearer(&key))
        .body(Bytes::new())
        .unwrap();
    assert_eq!(r.send(req).await.body().len(), 100);
}

#[tokio::test]
async fn a_streamed_body_can_break() {
    let r = rig_mode(modes::api_key());
    let key = r.vendor.typed("api_key", "alice", "api_key").unwrap();
    r.controls().stream(StreamMode::BreakAfter(5));
    let mut body = streamed(&r, &key, 100).await.into_body();
    let first = body.frame().await.unwrap().unwrap().into_data().unwrap();
    assert_eq!(first.len(), 5);
    assert!(body.frame().await.unwrap().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_stalled_body_never_completes() {
    let r = rig_mode(modes::api_key());
    let key = r.vendor.typed("api_key", "alice", "api_key").unwrap();
    r.controls().stream(StreamMode::Stall);
    let res = streamed(&r, &key, 100).await;
    assert_eq!(res.status(), 200, "the head arrives");
    let waited = tokio::time::timeout(Duration::from_secs(30), res.into_body().collect()).await;
    assert!(waited.is_err(), "the body never does");
}

#[tokio::test]
async fn redirects_are_returned_not_followed() {
    let site = Profile::site("site").serve(
        &Url::parse("https://site.example.com/moved").unwrap(),
        302,
        &[("location", "https://site.example.com/ok")],
        "",
    );
    let r = rig(site);
    let res = r.get("https://site.example.com/moved?x=1", &[]).await;
    assert_eq!(res.status(), 302);
    assert_eq!(res.headers()["location"], "https://site.example.com/ok");
    assert_eq!(r.vendor.requests().len(), 1);
}

#[test]
fn profiles_are_tunable() {
    let p = Profile::mcp(
        &Url::parse("https://mcp.example.com/").unwrap(),
        McpRegistration::Both,
    )
    .client_auth(ClientAuth::Post)
    .pkce_required(true)
    .refresh(true, false)
    .token_ttl(Some(60))
    .retired_clients(2)
    .account("carol", "Carol");
    assert_eq!(p.name, "mcp.example.com");
    assert_eq!(
        (p.client_auth, p.refresh, p.ttl, p.retired),
        (ClientAuth::Post, Some(false), Some(60), 2)
    );
    assert_eq!(p.accounts.len(), 3);
    let profile::Kind::Mcp(m) = &p.kind else {
        panic!("an MCP profile")
    };
    let server = m.fixed_server().expect("one server");
    assert_eq!(
        m.resource_of(&server),
        "https://mcp.example.com",
        "no trailing slash for a root URL"
    );
}

#[test]
#[should_panic(expected = "already served")]
fn two_vendors_cannot_share_a_host() {
    let r = rig_mode(modes::oauth_code());
    let mut twin = modes::oauth_code().profile;
    twin.name = "twin".into();
    r.vendor.install(twin, &Url::parse(REDIRECT).unwrap());
}

#[tokio::test]
async fn a_query_credential_is_never_echoed_back() {
    let def = crate::defs::parse(
        r#"
id: query_key
name: Query key
connect:
  kind: form
  credential: key
  fields: [{ name: api_key, label: API key, secret: true }]
api: { base_url: "https://api.query.example.com", auth: { kind: query, name: api_key } }
identify: { request: GET /me, account_id: /id, label: /name }
"#,
    )
    .unwrap();
    let r = rig(Profile::from_def(&def).unwrap());
    let key = r.vendor.typed("query_key", "alice", "api_key").unwrap();
    let res = r
        .get(
            &format!("https://api.query.example.com/v1/search?q=x&api_key={key}"),
            &[],
        )
        .await;
    assert_eq!(body(&res)["query"], "q=x");
    r.canaries
        .assert_absent("an API answer", std::str::from_utf8(res.body()).unwrap());
    let res = r
        .get("https://api.query.example.com/v1/search?q=x", &[])
        .await;
    assert_eq!(res.status(), 401);
}

#[tokio::test]
async fn a_catalog_mcp_server_plays_like_one_named_by_url() {
    let def = crate::defs::parse(
        r#"
id: tracker_mcp
name: Tracker
connect: { kind: mcp_oauth }
api: { base_url: "https://mcp.tracker.example.com", mcp_endpoint: /sse, auth: { kind: bearer } }
identify: { request: POST /, account_id: /id, label: /name }
"#,
    )
    .unwrap();
    let r = rig(Profile::from_def(&def).unwrap());
    assert_eq!(r.name, "tracker_mcp");
    assert!(r.secrets.clients.is_none());
    let prm = r
        .get(
            "https://mcp.tracker.example.com/.well-known/oauth-protected-resource/sse",
            &[],
        )
        .await;
    assert_eq!(
        body(&prm)["resource"],
        "https://mcp.tracker.example.com/sse"
    );
    let asm = r
        .get(
            "https://auth.mcp.tracker.example.com/.well-known/oauth-authorization-server",
            &[],
        )
        .await;
    let asm = body(&asm);
    assert_eq!(asm["client_id_metadata_document_supported"], true);
    assert!(
        asm.get("registration_endpoint").is_none(),
        "CIMD unless the test says otherwise"
    );
    let both = rig(Profile::from_def(&def)
        .unwrap()
        .mcp_registration(McpRegistration::Both));
    let asm = both
        .get(
            "https://auth.mcp.tracker.example.com/.well-known/oauth-authorization-server",
            &[],
        )
        .await;
    assert!(
        body(&asm).get("registration_endpoint").is_some(),
        "both ways in"
    );
}

#[tokio::test]
async fn a_catalog_mcp_server_under_a_base_path_joins_it_with_the_endpoint() {
    let def = crate::defs::parse(
        r#"
id: nested_mcp
name: Nested
connect: { kind: mcp_oauth }
api: { base_url: "https://tools.nested.example.com/v1/", mcp_endpoint: /mcp, auth: { kind: bearer } }
identify: { request: POST /, account_id: /id, label: /name }
"#,
    )
    .unwrap();
    let r = rig(Profile::from_def(&def).unwrap());
    let prm = r
        .get(
            "https://tools.nested.example.com/.well-known/oauth-protected-resource/v1/mcp",
            &[],
        )
        .await;
    assert_eq!(
        body(&prm)["resource"],
        "https://tools.nested.example.com/v1/mcp"
    );
    for bad in [
        "api: { base_url: \"https://mcp.example.com/{tenant}\", mcp_endpoint: /mcp, auth: { kind: bearer } }",
        "api: { base_url: \"https://mcp.example.com\", mcp_endpoint: mcp, auth: { kind: bearer } }",
        "api: { base_url: \"https://mcp.example.com\", mcp_endpoint: /mcp, auth: { kind: basic } }",
    ] {
        let text = format!(
            "id: bad_mcp\nname: Bad\nconnect: {{ kind: mcp_oauth }}\n{bad}\nidentify: {{ request: POST /, account_id: /id, label: /name }}\n"
        );
        let def = crate::defs::parse(&text).unwrap();
        assert!(Profile::from_def(&def).is_err(), "{bad}");
    }
}

#[tokio::test]
async fn a_catalog_mcp_server_per_account_answers_on_each_accounts_host() {
    let def = crate::defs::parse(
        r#"
id: tenant_mcp
name: Tenant
connect: { kind: mcp_oauth }
api: { base_url: "https://{tenant}.mcp.example.com", mcp_endpoint: /mcp, auth: { kind: bearer } }
identify: { request: POST /, account_id: /id, label: /name }
hooks: { connect: zendesk_subdomain }
"#,
    )
    .unwrap();
    let r = rig(Profile::from_def(&def).unwrap());
    let tenant = r
        .vendor
        .typed("tenant_mcp", "alice", "tenant")
        .expect("the connect page asks for the tenant");
    let prm = r
        .get(
            &format!("https://{tenant}.mcp.example.com/.well-known/oauth-protected-resource/mcp"),
            &[],
        )
        .await;
    assert_eq!(
        body(&prm)["resource"],
        format!("https://{tenant}.mcp.example.com/mcp")
    );
    assert_eq!(
        body(&prm)["authorization_servers"],
        json!(["https://auth.mcp.example.com"]),
        "one authorization server for every account"
    );
}
