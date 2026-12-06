//! Every live app's OAuth lifecycle against its mock vendor. See connect/docs/testing.md.
//!
//! Each scenario below is one function over an app id, and `each_app!` turns
//! it into one test per app, so a failure names the app:
//! `vendor_mock_test::<scenario>::<app>`. What a scenario expects comes from
//! the app's profile, never from the app's name.
//!
//! A case marked `#[ignore = "connect bug: ..."]` is one where the mock does
//! what the vendor's docs or recording say and Connect mishandles it. The
//! assertion stays, so the case passes once Connect is fixed: run them with
//! `cargo nextest run -p connect_server vendor_mock_test --run-ignored only`.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use axum::{
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header, request},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytes::Bytes;
use chrono::Utc;
use connect_registry::{
    ApiKeyAuth, ApiOAuth, App, AppId, ClientRegistration, Connector, ConsentRevokes, Revocation,
    Status, all_apps,
};
use connect_vendor_mock::{
    Fault, MockVendor, Profile, load_profile, load_profiles,
    profile::{ChallengeOn, Granted, Refresh, RegistrationKind, ScopeInResponse},
    profiles_dir,
};
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use sqlx::Row as _;
use tower::ServiceExt as _;
use url::Url;
use uuid::Uuid;

use crate::router::{Components, router};
use connect_api_connectors::outbound::google_drive::GoogleDriveApi;
use connect_connections::{
    domain::{
        Envelope, GrantCipher,
        oauth::{Client, OAuthClientRecord, OAuthRepository as _, OAuthService},
    },
    outbound::{
        cipher::{EnvelopeCipher, LocalKeyWrapper},
        oauth::VendorOAuth,
    },
};
use connect_core::domain::Grant;
use connect_store::{PostgresRepository, test_support::TestDatabase};

const PUBLIC_URL: &str = "https://connect.example";
const CUSTOMER_ORIGIN: &str = "https://customer.example";
const REDIRECT_URL: &str = "https://customer.example/done";
const USER: &str = "user-a";

/// Connect's own OAuth app at an `own_app` vendor.
const OWN_CLIENT_ID: &str = "mock-own-client";
const OWN_CLIENT_SECRET: &str = "mock-own-secret";

/// The user's own app at a `customer_app` vendor, in the shape Connect's
/// setup page accepts (Slack's: digits, a dot, digits; an alphanumeric secret).
const CUSTOMER_CLIENT_ID: &str = "1000000001.2000000002";
const CUSTOMER_CLIENT_SECRET: &str = "mockcustomersecret0001";

/// What `connect/tooling/calibrate.sh` sends for `token_error.json`.
const CALIBRATION_CLIENT_ID: &str = "macro-connect-calibration-not-a-real-client";
const CALIBRATION_REFRESH_TOKEN: &str = "macro-connect-calibration-not-a-real-token";

/// A vendor's window a test fills request by request; past this it takes the
/// mock's `RateLimitNow` instead.
const FILLABLE_WINDOW: u32 = 100;

fn observations_dir() -> PathBuf {
    profiles_dir().join("../observations")
}

fn profile(app: &str) -> Profile {
    load_profile(&profiles_dir().join(format!("{app}.toml"))).unwrap_or_else(|error| {
        panic!(
            "{error}\nSee connect/docs/testing.md, \"Adding an app\", for what a live app needs."
        )
    })
}

fn profiles() -> BTreeMap<String, Profile> {
    load_profiles(&profiles_dir()).unwrap_or_else(|error| panic!("{error}"))
}

/// One of an app's recorded files: `metadata.json`, `token_error.json`, `docs.json`.
fn observation(app: &str, file: &str) -> Value {
    let path = observations_dir().join(app).join(file);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn registry_app(app: &str) -> &'static App {
    all_apps()
        .unwrap()
        .iter()
        .find(|entry| entry.id.as_str() == app)
        .unwrap_or_else(|| {
            panic!("{app} has a profile and no crates/connect_registry/apps/{app}/app.toml")
        })
}

/// The profile kind a registry entry needs, when it has one.
fn registration_kind(app: &App) -> Option<RegistrationKind> {
    match app.client_registration {
        ClientRegistration::Cimd => Some(RegistrationKind::Cimd),
        ClientRegistration::Dcr => Some(RegistrationKind::Dcr),
        ClientRegistration::OwnApp => Some(RegistrationKind::OwnApp),
        ClientRegistration::ApiKey | ClientRegistration::CustomerApp => None,
    }
}

fn refreshes(profile: &Profile) -> bool {
    profile.token.refresh != Refresh::None
}

fn lifetime(profile: &Profile) -> Option<Duration> {
    profile
        .token
        .access_token_lifetime_seconds
        .map(Duration::from_secs)
}

fn rpc(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
}

/// What Connect, or the mock, answered.
struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Where the browser goes next: a redirect's `Location`, or where a
    /// submitted connect form's page navigates on to.
    fn location(&self) -> String {
        self.headers
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
            .or_else(|| self.onward())
            .unwrap_or_default()
    }

    /// The URL a submitted connect form's page navigates on to, if it is one.
    fn onward(&self) -> Option<String> {
        (self.status == StatusCode::OK)
            .then(|| connect_site::test_support::onward_url(&self.text()))
            .flatten()
    }

    /// The `error` code of one of Connect's error bodies.
    fn error(&self) -> String {
        self.json()["error"].as_str().unwrap_or_default().to_owned()
    }

    /// A tool call's text, or the whole body when it has none.
    fn tool_text(&self) -> String {
        self.json()["result"]["content"][0]["text"]
            .as_str()
            .map_or_else(|| self.text(), str::to_owned)
    }

    /// A JSON-RPC result that is not a tool error.
    fn is_rpc_success(&self) -> bool {
        let body = self.json();
        self.status == StatusCode::OK
            && body.get("result").is_some()
            && body["result"]["isError"] != true
    }
}

/// Connect, with one live app whose vendor is a mock.
struct Harness {
    profile: Profile,
    /// The app's registry entry, pointed at the mock.
    app: &'static App,
    mock: MockVendor,
    router: axum::Router,
    cipher: Arc<dyn GrantCipher>,
    customer_id: Uuid,
    key: String,
    database: TestDatabase,
}

impl Harness {
    /// The app's mock without its rate limit: the mock's clock stands still,
    /// so a vendor's five requests a second would be five in all.
    async fn start(app: &str) -> Self {
        Self::build(app, false).await
    }

    async fn start_rate_limited(app: &str) -> Self {
        Self::build(app, true).await
    }

    async fn build(app_id: &str, rate_limited: bool) -> Self {
        Self::build_with(app_id, rate_limited, |_, _| {}).await
    }

    /// A test app on `app_id`'s mock: Connect at `app_id`'s registry entry,
    /// changed by `adjust` before anything starts, with the mock's profile.
    async fn start_adjusted(app_id: &str, adjust: impl FnOnce(&mut App, &mut Profile)) -> Self {
        Self::build_with(app_id, false, adjust).await
    }

    /// An app on `base`'s mock, renamed `isolated`, whose consent revokes as
    /// `revokes` says; the mock revokes too where that is known.
    async fn start_isolated(base: &str, revokes: ConsentRevokes) -> Self {
        Self::start_adjusted(base, |app, profile| {
            app.id = AppId::parse("isolated").unwrap();
            app.consent_revokes = Some(revokes);
            profile.token.workers_oauth_provider = revokes == ConsentRevokes::ClientGrants;
        })
        .await
    }

    async fn build_with(
        app_id: &str,
        rate_limited: bool,
        adjust: impl FnOnce(&mut App, &mut Profile),
    ) -> Self {
        let mut profile = profile(app_id);
        let mut entry = registry_app(app_id).clone();
        adjust(&mut entry, &mut profile);
        let entry = &entry;
        let mut mock = MockVendor::start(profile.clone()).await;
        if !rate_limited {
            mock = mock.without_rate_limit();
        }
        if entry.customer_app {
            mock = mock.with_client(CUSTOMER_CLIENT_ID, Some(CUSTOMER_CLIENT_SECRET));
        } else if entry.client_registration == ClientRegistration::OwnApp {
            mock = mock.with_client(OWN_CLIENT_ID, Some(OWN_CLIENT_SECRET));
        }

        let mut app = entry.clone();
        // A pending app is consented to on dev the same way (`previewApps`).
        app.status = Status::Live;
        if !profile.discovery.api_only {
            app.mcp_url = if app.tenant.is_some() {
                mock.mcp_url_template()
            } else {
                mock.mcp_url()
            };
        }
        // A site picked from a list (Datadog's): the mock's tenant is the one.
        if let Some(tenant) = app
            .tenant
            .as_mut()
            .filter(|tenant| !tenant.choices.is_empty())
        {
            tenant.choices = vec![connect_registry::TenantChoice {
                value: "mock-tenant".into(),
                label: "Mock".into(),
                settings_url: None,
            }];
            tenant.legacy = tenant.legacy.as_ref().map(|_| "mock-tenant".into());
        }
        app.revocation_url = entry.revocation_url.as_ref().map(|_| mock.revocation_url());
        // The mock revokes as RFC 7009 does, whatever the vendor's own style.
        app.revocation = Revocation::Rfc7009;
        // A key-only API's check read is the mock's.
        app.api_key = entry.api_key.as_ref().map(|api_key| ApiKeyAuth {
            check_url: mock
                .api_key_check_url()
                .expect("an app with [api_key] has a profile with [api_key]"),
            ..api_key.clone()
        });
        // An API connector's `[api]` flow is the one the mock imitates. Any
        // other app's `[api]` flow runs at the vendor's regular OAuth server,
        // which no observation records: here those apps connect through
        // their MCP server's authorization server alone.
        app.api = entry
            .api
            .as_ref()
            .filter(|_| profile.discovery.api_only)
            .map(|api| ApiOAuth {
                authorization_url: mock.authorization_url(),
                token_url: mock.token_url(),
                // The mock revokes at the app's one endpoint.
                revocation_url: None,
                revocation: connect_registry::Revocation::Token,
                ..api.clone()
            });
        let mut own_apps = HashMap::new();
        if entry.client_registration == ClientRegistration::OwnApp {
            own_apps.insert(
                entry.id.as_str().to_owned(),
                Client {
                    id: OWN_CLIENT_ID.to_owned(),
                    secret: Some(OWN_CLIENT_SECRET.to_owned().into()),
                    kind: ClientRegistration::OwnApp,
                },
            );
        }

        let database = TestDatabase::new().await;
        let apps: &'static [App] = Box::leak(vec![app].into_boxed_slice());
        let repository = Arc::new(PostgresRepository::new(database.pool().clone()));
        let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
            LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
        )));
        let oauth = Arc::new(OAuthService::new(
            repository.clone(),
            cipher.clone(),
            Arc::new(VendorOAuth::new().unwrap()),
            apps,
            Url::parse(PUBLIC_URL).unwrap(),
            own_apps,
        ));
        let router = router(Components {
            google_drive: GoogleDriveApi::with_base_url(Url::parse(&mock.uri()).unwrap()).unwrap(),
            google_apis: connect_api_connectors::outbound::google_rest::GoogleApis::with_base_url(
                Url::parse(&mock.uri()).unwrap(),
            )
            .unwrap(),
            slack: connect_api_connectors::outbound::slack::SlackApi::with_base_url(
                Url::parse(&mock.uri()).unwrap(),
            )
            .unwrap(),
            autodesk: connect_api_connectors::outbound::autodesk::AutodeskApi::with_base_url(
                Url::parse(&mock.uri()).unwrap(),
            )
            .unwrap(),
            highlevel: connect_api_connectors::outbound::highlevel::HighLevelApi::with_base_url(
                Url::parse(&mock.uri()).unwrap(),
            )
            .unwrap(),
            ..Components::new(apps, repository.clone(), oauth).unwrap()
        });
        let key = repository
            .create_customer_with_origins("Macro", &[CUSTOMER_ORIGIN.to_owned()])
            .await
            .unwrap();
        let customer_id = repository.authenticate(&key).await.unwrap();
        Self {
            profile,
            app: &apps[0],
            mock,
            router,
            cipher,
            customer_id,
            key: key.as_str().to_owned(),
            database,
        }
    }

    fn id(&self) -> &str {
        self.app.id.as_str()
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        Answer {
            status: parts.status,
            headers: parts.headers,
            body: body.collect().await.unwrap().to_bytes(),
        }
    }

    /// A request as the customer, with its key.
    fn customer(&self, method: Method, uri: &str) -> request::Builder {
        Request::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {}", self.key))
    }

    /// A request as the user's browser: no key.
    async fn browse(&self, uri: &str) -> Answer {
        self.send(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
    }

    /// The user's browser submits a form on one of Connect's connect pages.
    async fn submit(&self, path: &str, form: &str) -> Answer {
        self.send(
            Request::builder()
                .method(Method::POST)
                .uri(path)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form.to_owned()))
                .unwrap(),
        )
        .await
    }

    /// Starts a connect session for `user`: the path of its connect page.
    async fn connect_path(&self, user: &str) -> String {
        let app = self.id();
        let session = self
            .send(
                self.customer(Method::POST, "/v1/connect-sessions")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "external_user_id": user,
                            "app_id": app,
                            "redirect_url": REDIRECT_URL,
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await;
        assert_eq!(session.status, StatusCode::OK, "{app}: connect session");
        let connect_url = session.json()["connect_url"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        Url::parse(&connect_url).unwrap().path().to_owned()
    }

    /// The key the vendor's key-only API takes, pasted as `api_key`.
    fn api_key_form(key: &str) -> String {
        url::form_urlencoded::Serializer::new(String::new())
            .append_pair("api_key", key)
            .finish()
    }

    /// Whether the vendor's key-only API answers its check read for
    /// `bearer`, asked without Connect.
    async fn key_reads(&self, bearer: &str) -> bool {
        let url = self
            .mock
            .api_key_check_url()
            .expect("the profile has [api_key]");
        let response = reqwest::Client::new()
            .get(url)
            .bearer_auth(bearer)
            .send()
            .await
            .unwrap();
        response.status().is_success()
    }

    /// The vendor's MCP access token after Connect has had its turn to
    /// refresh it: the token export's. An app whose API takes the user's key
    /// exports the key, so there a tool call through the gateway spends the
    /// grant, and the token is the stored one.
    async fn mcp_token(&self) -> String {
        if self.mock.api_key().is_none() {
            return self.export_ok().await;
        }
        self.call_tool_ok().await;
        self.stored_grant().await.1.access_token.clone()
    }

    /// The customer spends the user's MCP grant: the token export, or, for
    /// an app whose export is the user's key, a tool call through the
    /// gateway. Either refreshes a token that is due, and answers the same
    /// errors when it can't.
    async fn spend_grant(&self) -> Answer {
        if self.mock.api_key().is_none() {
            self.export().await
        } else {
            self.call_tool().await
        }
    }

    /// Starts a connect session and follows it to where Connect sends the
    /// user: the vendor's authorization URL. An app that shows a page of
    /// Connect's own first (the user's own app, its account, an admin's setup) is taken
    /// through it.
    async fn authorization_url(&self) -> String {
        self.authorization_url_for(USER).await
    }

    async fn authorization_url_for(&self, user: &str) -> String {
        let app = self.id();
        let path = self.connect_path(user).await;

        let mut page = self.browse(&path).await;
        if self.app.customer_app {
            assert_eq!(page.status, StatusCode::OK, "{app}: own-app setup page");
            let form =
                format!("client_id={CUSTOMER_CLIENT_ID}&client_secret={CUSTOMER_CLIENT_SECRET}");
            page = self
                .send(
                    Request::builder()
                        .method(Method::POST)
                        .uri(&path)
                        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                        .body(Body::from(form))
                        .unwrap(),
                )
                .await;
        } else if self.app.tenant.is_some() {
            assert_eq!(page.status, StatusCode::OK, "{app}: tenant page");
            page = self
                .send(
                    Request::builder()
                        .method(Method::POST)
                        .uri(&path)
                        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                        .body(Body::from("tenant=mock-tenant"))
                        .unwrap(),
                )
                .await;
            if self
                .app
                .tenant
                .as_ref()
                .and_then(|tenant| tenant.byo)
                .is_some()
                && page.status == StatusCode::OK
                && page.onward().is_none()
            {
                let form = {
                    let mut form = url::form_urlencoded::Serializer::new(String::new());
                    form.append_pair("connection_url", &self.mock.connection_url().unwrap())
                        .append_pair("client_id", CUSTOMER_CLIENT_ID)
                        .append_pair("client_secret", CUSTOMER_CLIENT_SECRET);
                    form.finish()
                };
                page = self
                    .send(
                        Request::builder()
                            .method(Method::POST)
                            .uri(&path)
                            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                            .body(Body::from(form))
                            .unwrap(),
                    )
                    .await;
            }
        }
        // A key-only API's key comes after the app and tenant, before org
        // setup and the vendor's consent.
        if let Some(key) = self.mock.api_key() {
            assert!(
                page.status == StatusCode::OK
                    && page.onward().is_none()
                    && asks_for_api_key(&page.text()),
                "{app}: Connect did not ask for the API key: {} {}",
                page.status,
                page.text()
            );
            page = self.submit(&path, &Self::api_key_form(&key)).await;
        }
        // An app or typed tenant page of Connect's own stands in for org
        // setup; a site picked from a list is followed by it.
        if !self.app.customer_app
            && self
                .app
                .tenant
                .as_ref()
                .is_none_or(|tenant| !tenant.choices.is_empty())
            && self
                .app
                .org_setup
                .as_ref()
                .is_some_and(|setup| setup.required)
        {
            assert_eq!(page.status, StatusCode::OK, "{app}: org setup page");
            page = self.browse(&format!("{path}?proceed=1")).await;
        }
        assert!(
            page.status == StatusCode::SEE_OTHER || page.onward().is_some(),
            "{app}: Connect did not send the user to the vendor: {}",
            page.text()
        );
        let url = page.location();
        assert!(
            url.starts_with(&self.mock.authorization_url()),
            "{app}: Connect sent the user to {url}, not the vendor's authorization endpoint {}",
            self.mock.authorization_url()
        );
        url
    }

    /// Follows the vendor's redirect to Connect's callback, and returns
    /// where Connect sends the user next: the customer's page.
    async fn callback(&self, vendor_redirect: &str) -> String {
        let app = self.id();
        let url = Url::parse(vendor_redirect).unwrap();
        // A DCR client of an app that isolates customers is the customer's
        // own, with its own callback.
        let expected = if self.app.client_per_customer()
            && self.app.client_registration == ClientRegistration::Dcr
        {
            format!(
                "{PUBLIC_URL}/v1/oauth/callback/{}",
                connect_connections::domain::oauth::client_partition(self.customer_id)
            )
        } else {
            format!("{PUBLIC_URL}/v1/oauth/callback")
        };
        assert_eq!(
            format!("{}{}", url.origin().ascii_serialization(), url.path()),
            expected,
            "{app}: the vendor redirected somewhere other than Connect's callback"
        );
        let answer = self
            .browse(&format!(
                "{}?{}",
                url.path(),
                url.query().unwrap_or_default()
            ))
            .await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{app}: callback");
        answer.location()
    }

    /// The whole connect flow, with the user granting `grant` at the
    /// vendor's consent screen (`None`: everything asked). Returns the
    /// customer page Connect lands on.
    async fn connect(&self, grant: Option<&[&str]>) -> String {
        let url = self.authorization_url().await;
        let back = self
            .mock
            .try_consent(&url, grant)
            .await
            .unwrap_or_else(|reason| {
                panic!("{}: the vendor showed an error page: {reason}", self.id())
            });
        self.callback(&back).await
    }

    async fn connect_ok(&self) {
        let landed = self.connect(None).await;
        assert!(
            landed.starts_with(REDIRECT_URL) && landed.contains("status=connected"),
            "{}: connecting ended at {landed}",
            self.id()
        );
    }

    async fn connections(&self) -> Value {
        let answer = self
            .send(
                self.customer(Method::GET, &format!("/v1/users/{USER}/connections"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{}: connections", self.id());
        answer.json()
    }

    /// The connection's status as the customer sees it; `None` without one.
    async fn status(&self) -> Option<String> {
        self.connections().await[0]["status"]
            .as_str()
            .map(str::to_owned)
    }

    async fn scopes(&self) -> BTreeSet<String> {
        self.connections().await[0]["scopes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|scope| scope.as_str().map(str::to_owned))
            .collect()
    }

    async fn export(&self) -> Answer {
        let uri = format!("/v1/users/{USER}/connections/{}/token", self.id());
        self.send(
            self.customer(Method::GET, &uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    /// An export that must work; the access token.
    async fn export_ok(&self) -> String {
        let answer = self.export().await;
        assert_eq!(
            answer.status,
            StatusCode::OK,
            "{}: token export: {}",
            self.id(),
            answer.text()
        );
        answer.json()["accessToken"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    /// One MCP request through Connect's gateway.
    async fn mcp(&self, method: &str, params: Value) -> Answer {
        let uri = format!("/v1/users/{USER}/mcp/{}", self.id());
        self.send(
            self.customer(Method::POST, &uri)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ACCEPT, "application/json, text/event-stream")
                .body(Body::from(rpc(method, params).to_string()))
                .unwrap(),
        )
        .await
    }

    /// A read-only tool call that reaches the vendor: one of the mock's MCP
    /// tools, or one of Connect's own over the mock's Drive API.
    async fn call_tool(&self) -> Answer {
        let params = if self.profile.discovery.api_only {
            let (name, arguments, _) = api_read(self.id());
            json!({"name": name, "arguments": arguments})
        } else {
            json!({"name": "mock_search", "arguments": {"query": "launch"}})
        };
        self.mcp("tools/call", params).await
    }

    async fn call_tool_ok(&self) {
        let answer = self.call_tool().await;
        assert!(
            answer.is_rpc_success(),
            "{}: tools/call through the gateway: {} {}",
            self.id(),
            answer.status,
            answer.text()
        );
    }

    async fn disconnect(&self) -> Answer {
        let uri = format!("/v1/users/{USER}/connections/{}", self.id());
        self.send(
            self.customer(Method::DELETE, &uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    /// Whether the vendor itself takes `token`, asked without Connect.
    async fn vendor_accepts(&self, token: &str) -> bool {
        let http = reqwest::Client::new();
        let request = if self.profile.discovery.api_only {
            http.get(format!("{}{}", self.mock.uri(), api_read(self.id()).2))
        } else {
            http.post(
                self.mock
                    .connection_url()
                    .unwrap_or_else(|| self.mock.mcp_url()),
            )
            .json(&rpc("tools/list", json!({})))
        };
        let response = request.bearer_auth(token).send().await.unwrap();
        // Slack refuses a token with HTTP 200 and `ok: false`.
        response.status() == reqwest::StatusCode::OK
            && response
                .json::<Value>()
                .await
                .map_or(true, |body| body["ok"] != false)
    }

    /// The grant Connect has stored, opened, and its connection's id.
    #[expect(
        clippy::disallowed_methods,
        reason = "Connect tests use runtime-checked SQLx queries against their own test database"
    )]
    async fn stored_grant(&self) -> (Uuid, Grant) {
        let row = sqlx::query(
            "SELECT g.connection_id, g.ciphertext, g.nonce, g.encrypted_data_key, g.kms_key_id, g.encryption_version, g.access_token_expires_at FROM connections c JOIN grants g ON g.connection_id = c.id WHERE c.customer_id = $1 AND c.external_user_id = $2 AND c.app_id = $3",
        )
        .bind(self.customer_id)
        .bind(USER)
        .bind(self.id())
        .fetch_one(self.database.pool())
        .await
        .unwrap();
        let connection_id: Uuid = row.get("connection_id");
        let envelope = Envelope {
            ciphertext: row.get("ciphertext"),
            nonce: row.get("nonce"),
            encrypted_data_key: row.get("encrypted_data_key"),
            kms_key_id: row.get("kms_key_id"),
            encryption_version: row.get("encryption_version"),
            access_token_expires_at: row.get("access_token_expires_at"),
            refresh_by: None,
        };
        let grant = self
            .cipher
            .open(self.customer_id, connection_id, &envelope)
            .await
            .unwrap();
        (connection_id, grant)
    }

    async fn stored_refresh_token(&self) -> Option<String> {
        self.stored_grant().await.1.refresh_token.clone()
    }

    /// Changes the stored grant in place, sealed as Connect seals it.
    #[expect(
        clippy::disallowed_methods,
        reason = "Connect tests use runtime-checked SQLx queries against their own test database"
    )]
    async fn rewrite_grant(&self, change: impl FnOnce(&mut Grant)) {
        let (connection_id, mut grant) = self.stored_grant().await;
        change(&mut grant);
        let envelope = self
            .cipher
            .seal(self.customer_id, connection_id, &grant)
            .await
            .unwrap();
        sqlx::query("UPDATE grants SET ciphertext = $2, nonce = $3, encrypted_data_key = $4, kms_key_id = $5, encryption_version = $6, access_token_expires_at = $7 WHERE connection_id = $1")
            .bind(connection_id)
            .bind(&envelope.ciphertext)
            .bind(&envelope.nonce)
            .bind(&envelope.encrypted_data_key)
            .bind(&envelope.kms_key_id)
            .bind(envelope.encryption_version)
            .bind(envelope.access_token_expires_at)
            .execute(self.database.pool())
            .await
            .unwrap();
    }

    /// Makes Connect consider the stored access token due. Connect decides
    /// that from the expiry sealed in the grant, on its own clock, so the
    /// test ages the grant; the mock's clock can't move Connect's.
    async fn age_grant(&self) {
        self.rewrite_grant(|grant| {
            grant.expires_at = Some(Utc::now() - chrono::Duration::seconds(1));
        })
        .await;
    }

    /// The access token's lifetime passes: at the vendor, where it has one,
    /// and in Connect's stored grant. A vendor that issues no refresh token
    /// and no expiry has nothing to expire, so there this does nothing.
    async fn expire_access_token(&self) {
        if let Some(lifetime) = lifetime(&self.profile) {
            self.mock.advance(lifetime);
        }
        if refreshes(&self.profile) {
            self.age_grant().await;
        }
    }

    /// Token requests of `grant_type` the vendor has seen, failed ones included.
    fn token_requests(&self, grant_type: &str) -> usize {
        self.mock
            .recorded()
            .token_requests
            .iter()
            .filter(|(kind, _)| kind == grant_type)
            .count()
    }

    async fn assert_needs_reauth(&self, answer: &Answer, what: &str) {
        let app = self.id();
        assert_eq!(
            (answer.status, answer.error().as_str()),
            (StatusCode::CONFLICT, "needs_reauth"),
            "{app}: {what}: {}",
            answer.text()
        );
        assert_eq!(
            self.status().await.as_deref(),
            Some("needs_reauth"),
            "{app}: {what}"
        );
    }

    /// The vendor's rate-limit answer, as it reaches the gateway's caller.
    fn assert_rate_limited(&self, answer: &Answer) {
        let app = self.id();
        let limit = self.profile.api.rate_limit.as_ref();
        let status = limit.map_or(429, |limit| limit.status);
        if self.profile.discovery.api_only {
            // Connect's own MCP server reports the API's refusal as a tool
            // error, in the vendor's words.
            let body = answer.json();
            assert_eq!(answer.status, StatusCode::OK, "{app}: {}", answer.text());
            assert_eq!(body["result"]["isError"], true, "{app}: {body}");
            assert!(
                answer.tool_text().contains(&status.to_string()),
                "{app}: the tool error does not name the vendor's {status}: {body}"
            );
            return;
        }
        assert_eq!(
            answer.status.as_u16(),
            status,
            "{app}: the vendor's rate-limit status did not reach the caller: {}",
            answer.text()
        );
        if let Some(body) = limit.and_then(|limit| limit.body.as_ref()) {
            assert_eq!(
                answer.json(),
                serde_json::to_value(body).unwrap(),
                "{app}: the vendor's rate-limit body did not reach the caller"
            );
        }
    }
}

/// One test per app for a scenario: `vendor_mock_test::<scenario>::<app>`.
/// `every_scenario_runs_for_every_profile_it_applies_to` holds each list to
/// the profiles, so a new app can't be left out of one.
macro_rules! each_app {
    ($scenario:ident: $($(#[$attribute:meta])* $app:ident),+ $(,)?) => {
        mod $scenario {
            pub(super) const APPS: &[&str] = &[$(stringify!($app)),+];
            $(
                $(#[$attribute])*
                #[tokio::test]
                async fn $app() {
                    super::$scenario(stringify!($app)).await;
                }
            )+
        }
    };
}

/// Whether a page is Connect's form for a key-only API's key.
fn asks_for_api_key(html: &str) -> bool {
    html.contains("<form") && (html.contains("name=api_key") || html.contains(r#"name="api_key""#))
}

/// What a missing piece costs, and how to add it: connect/docs/testing.md's how-to.
const ADDING_AN_APP: &str = "See connect/docs/testing.md, \"Adding an app\": an app's status becomes live only with its observations, its profile, and a live check pass.";

/// The go-live gate: a live app without a mock is a live app nothing tests.
#[test]
fn every_live_app_has_a_profile_and_observations() {
    let apps = all_apps().unwrap();
    let mut missing = Vec::new();
    for app in apps.iter().filter(|app| app.status == Status::Live) {
        let id = app.id.as_str();
        let observations = observations_dir().join(id);
        for (file, how) in [
            (
                "metadata.json",
                format!("run `connect/tooling/calibrate.sh {id}` to record it"),
            ),
            (
                "token_error.json",
                format!("run `connect/tooling/calibrate.sh {id}` to record it"),
            ),
            (
                "docs.json",
                "write it from the vendor's own documentation, with the URLs read (copy a sibling's shape)".to_owned(),
            ),
        ] {
            let path = observations.join(file);
            let parsed = fs::read_to_string(&path)
                .map_err(|error| error.to_string())
                .and_then(|text| {
                    serde_json::from_str::<Value>(&text).map_err(|error| error.to_string())
                });
            if let Err(error) = parsed {
                missing.push(format!(
                    "{id}: crates/connect_vendor_mock/observations/{id}/{file}: {error}. Add it: {how}."
                ));
            }
        }

        let path = profiles_dir().join(format!("{id}.toml"));
        if !path.is_file() {
            missing.push(format!(
                "{id}: no crates/connect_vendor_mock/profiles/{id}.toml. Add it: start from the profile of an app with the same client_registration and take every value from crates/connect_vendor_mock/observations/{id}/ (crates/connect_vendor_mock/profiles/README.md)."
            ));
            continue;
        }
        let profile = match load_profile(&path) {
            Ok(profile) => profile,
            Err(error) => {
                missing.push(format!("{id}: the profile does not load: {error}"));
                continue;
            }
        };
        match registration_kind(app) {
            Some(kind) if kind == profile.registration.kind => {}
            Some(kind) => missing.push(format!(
                "{id}: crates/connect_vendor_mock/profiles/{id}.toml has registration.kind = {:?}, and crates/connect_registry/apps/{id}/app.toml has client_registration = {kind:?}. Make the profile match the registry (probe first: connect/docs/probing.md).",
                profile.registration.kind
            )),
            None => missing.push(format!(
                "{id}: client_registration = {:?} has no OAuth server to mock; a profile's registration.kind is dcr, cimd, or own_app.",
                app.client_registration
            )),
        }
        if profile.token.workers_oauth_provider != app.consent_ends_older_grants() {
            missing.push(format!(
                "{id}: crates/connect_vendor_mock/profiles/{id}.toml has token.workers_oauth_provider = {}, and crates/connect_registry/apps/{id}/app.toml has consent_revokes = {:?}. The profile imitates only what is known: true exactly for consent_revokes = \"client_grants\".",
                profile.token.workers_oauth_provider, app.consent_revokes
            ));
        }
        if profile.discovery.api_only != (app.connector == Connector::Api) {
            missing.push(format!(
                "{id}: crates/connect_vendor_mock/profiles/{id}.toml has discovery.api_only = {}, and crates/connect_registry/apps/{id}/app.toml has connector = {:?}. api_only is true exactly for connector = \"api\".",
                profile.discovery.api_only, app.connector
            ));
        }
        match (&app.api_key, &profile.api_key) {
            (None, None) => {}
            (Some(registry), Some(mocked)) => {
                let path = profiles_dir().join("../../..").join(&mocked.observed);
                let observed = fs::read_to_string(&path)
                    .ok()
                    .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                    .unwrap_or(Value::Null);
                if observed["check_url"] != registry.check_url.as_str() {
                    missing.push(format!(
                        "{id}: {} has check_url {}, and crates/connect_registry/apps/{id}/app.toml has api_key.check_url = {:?}. Record the read the registry names.",
                        mocked.observed, observed["check_url"], registry.check_url
                    ));
                }
                if registry.prefix.as_deref() != Some(mocked.prefix.as_str()) {
                    missing.push(format!(
                        "{id}: crates/connect_vendor_mock/profiles/{id}.toml has api_key.prefix = {:?}, and crates/connect_registry/apps/{id}/app.toml has api_key.prefix = {:?}.",
                        mocked.prefix, registry.prefix
                    ));
                }
            }
            (registry, mocked) => missing.push(format!(
                "{id}: crates/connect_registry/apps/{id}/app.toml {} [api_key], and crates/connect_vendor_mock/profiles/{id}.toml {}. A profile has [api_key] exactly when its app does, with the vendor's recorded api_key.json.",
                if registry.is_some() { "has" } else { "has no" },
                if mocked.is_some() { "has one" } else { "has none" },
            )),
        }
    }

    let known = |id: &str| apps.iter().any(|app| app.id.as_str() == id);
    for entry in fs::read_dir(profiles_dir()).unwrap() {
        let path = entry.unwrap().path();
        let stem = path.file_stem().and_then(|stem| stem.to_str());
        if let Some(id) = stem.filter(|_| path.extension().is_some_and(|ext| ext == "toml"))
            && !known(id)
        {
            missing.push(format!(
                "{id}: crates/connect_vendor_mock/profiles/{id}.toml is a profile for an app that is not in crates/connect_registry/apps/. Delete it, or add the app (connect-add-app)."
            ));
        }
    }
    for entry in fs::read_dir(observations_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().and_then(|name| name.to_str());
        if let Some(id) = name.filter(|_| path.is_dir())
            && !known(id)
        {
            missing.push(format!(
                "{id}: crates/connect_vendor_mock/observations/{id}/ records an app that is not in crates/connect_registry/apps/. Delete it, or add the app (connect-add-app)."
            ));
        }
    }
    assert!(
        missing.is_empty(),
        "live apps and their mock vendors disagree:\n  {}\n{ADDING_AN_APP}",
        missing.join("\n  ")
    );
}

/// A scenario, the apps it has a test for, and the profiles it applies to.
type Scenario = (&'static str, &'static [&'static str], fn(&Profile) -> bool);

const SCENARIOS: &[Scenario] = &[
    ("lifecycle", lifecycle::APPS, |_| true),
    ("granted_scopes", granted_scopes::APPS, |_| true),
    (
        "transient_token_errors",
        transient_token_errors::APPS,
        refreshes,
    ),
    ("invalid_grant", invalid_grant::APPS, refreshes),
    ("revoked_at_the_vendor", revoked_at_the_vendor::APPS, |_| {
        true
    }),
    (
        "reused_refresh_token",
        reused_refresh_token::APPS,
        |profile| profile.token.refresh == Refresh::Rotating,
    ),
    ("rate_limit", rate_limit::APPS, |_| true),
    (
        "forgotten_dcr_client",
        forgotten_dcr_client::APPS,
        |profile| profile.registration.kind == RegistrationKind::Dcr,
    ),
    ("calibrated_discovery", calibrated_discovery::APPS, |_| true),
    (
        "calibrated_token_error",
        calibrated_token_error::APPS,
        |_| true,
    ),
    ("wrong_api_key", wrong_api_key::APPS, |profile| {
        profile.api_key.is_some()
    }),
];

#[test]
fn every_scenario_runs_for_every_profile_it_applies_to() {
    let profiles = profiles();
    let mut wrong = Vec::new();
    for (scenario, listed, applies) in SCENARIOS {
        let listed: BTreeSet<&str> = listed.iter().copied().collect();
        let applicable: BTreeSet<&str> = profiles
            .iter()
            .filter(|(_, profile)| applies(profile))
            .map(|(app, _)| app.as_str())
            .collect();
        for app in applicable.difference(&listed) {
            wrong.push(format!(
                "{scenario} applies to {app}: add `{app}` to `each_app!({scenario}: ...)` in crates/connect_server/src/vendor_mock_test.rs"
            ));
        }
        for app in listed.difference(&applicable) {
            wrong.push(format!(
                "{scenario} does not apply to {app}'s profile: remove `{app}` from `each_app!({scenario}: ...)`"
            ));
        }
    }
    assert!(wrong.is_empty(), "\n  {}", wrong.join("\n  "));
}

/// Connect, export, the gateway, refresh in the vendor's mode, disconnect.
async fn lifecycle(app: &str) {
    let vendor = Harness::start(app).await;
    let profile = &vendor.profile;
    let dcr = profile.registration.kind == RegistrationKind::Dcr;

    vendor.connect_ok().await;
    let recorded = vendor.mock.recorded();
    assert_eq!(recorded.registrations, u32::from(dcr), "{app}");
    assert_eq!(
        (recorded.authorizations, recorded.code_exchanges),
        (1, 1),
        "{app}"
    );
    for scope in &vendor.app.scopes {
        assert!(
            recorded.requested_scopes[0]
                .split(' ')
                .any(|asked| asked == scope),
            "{app}: Connect did not ask the vendor for {scope}: {:?}",
            recorded.requested_scopes[0]
        );
    }
    assert_eq!(vendor.status().await.as_deref(), Some("active"), "{app}");

    // Export hands the customer the vendor's own token: the MCP grant's,
    // or the user's key where the vendor's API takes only that.
    let exported = vendor.export().await;
    assert_eq!(
        exported.status,
        StatusCode::OK,
        "{app}: {}",
        exported.text()
    );
    let exported_token = exported.json()["accessToken"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let api_key = vendor.mock.api_key();
    let first_token = if let Some(key) = &api_key {
        assert_eq!(&exported_token, key, "{app}: the export is the user's key");
        assert!(
            exported.json()["expiresAt"].is_null(),
            "{app}: a key doesn't expire"
        );
        assert_eq!(
            vendor.mock.recorded().api_key_requests,
            1,
            "{app}: Connect checked the key once, at connect"
        );
        assert!(
            vendor.key_reads(key).await,
            "{app}: the exported key reads the vendor's API"
        );
        let mcp_token = vendor.stored_grant().await.1.access_token.clone();
        assert!(
            !vendor.key_reads(&mcp_token).await,
            "{app}: the vendor's API refuses its own OAuth token"
        );
        mcp_token
    } else {
        assert_eq!(
            exported.json()["expiresAt"].is_null(),
            lifetime(profile).is_none(),
            "{app}: expiresAt is there exactly when the vendor sends expires_in"
        );
        exported_token
    };
    // A workers-oauth-provider vendor's token is `userId:grantId:secret`; a
    // JWT vendor's (HighLevel's) ends in the secret as its signature.
    let secret = first_token.rsplit([':', '.']).next().unwrap_or_default();
    assert!(secret.starts_with("mock-at-"), "{app}");
    assert!(vendor.vendor_accepts(&first_token).await, "{app}");
    assert_eq!(
        vendor.stored_refresh_token().await.is_some(),
        refreshes(profile),
        "{app}: a refresh token is stored exactly when the vendor issues one"
    );

    // The gateway reaches the vendor with it.
    let initialized = vendor
        .mcp(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "vendor_mock_test", "version": "0"},
            }),
        )
        .await;
    assert!(
        initialized.is_rpc_success(),
        "{app}: {}",
        initialized.text()
    );
    let listed = vendor.mcp("tools/list", json!({})).await;
    assert!(listed.is_rpc_success(), "{app}: {}", listed.text());
    let tools = listed.json()["result"]["tools"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(!tools.is_empty(), "{app}: tools/list listed no tools");
    if !profile.discovery.api_only {
        assert!(
            tools.iter().any(|tool| tool["name"] == "mock_search"),
            "{app}: tools/list did not come from the vendor: {tools:?}"
        );
    }
    let calls = vendor.mock.recorded().api_calls;
    vendor.call_tool_ok().await;
    assert!(
        vendor.mock.recorded().api_calls > calls,
        "{app}: tools/call never reached the vendor"
    );

    if refreshes(profile) {
        // The token comes due: the next export refreshes it first.
        let first_refresh_token = vendor.stored_refresh_token().await;
        vendor.expire_access_token().await;
        let second_token = vendor.mcp_token().await;
        assert_ne!(second_token, first_token, "{app}");
        assert_eq!(vendor.mock.recorded().refreshes, 1, "{app}");
        assert!(vendor.vendor_accepts(&second_token).await, "{app}");
        if lifetime(profile).is_some() {
            assert!(!vendor.vendor_accepts(&first_token).await, "{app}");
        }
        let second_refresh_token = vendor.stored_refresh_token().await;
        match profile.token.refresh {
            Refresh::Rotating => {
                assert_ne!(
                    second_refresh_token, first_refresh_token,
                    "{app}: the vendor rotated the refresh token and Connect kept the old one"
                );
                // Past the grace period only the new one works, and using
                // the old one would cost the grant.
                vendor.mock.advance(Duration::from_secs(
                    profile.token.rotation_grace_seconds + 1,
                ));
                vendor.expire_access_token().await;
                vendor.mcp_token().await;
                assert_eq!(vendor.mock.recorded().refreshes, 2, "{app}");
            }
            _ => assert_eq!(
                second_refresh_token, first_refresh_token,
                "{app}: a refresh response without a refresh token keeps the stored one"
            ),
        }

        // The vendor's clock runs out before Connect's: its 401 drives the
        // refresh, and the caller's request is sent again.
        if let Some(lifetime) = lifetime(profile) {
            let refreshes = vendor.mock.recorded().refreshes;
            let stale = vendor.mcp_token().await;
            vendor.mock.advance(lifetime);
            assert!(!vendor.vendor_accepts(&stale).await, "{app}");
            vendor.call_tool_ok().await;
            assert_eq!(vendor.mock.recorded().refreshes, refreshes + 1, "{app}");
            assert_ne!(vendor.mcp_token().await, stale, "{app}");
        }
    } else {
        // Nothing to refresh and nothing that expires: time changes nothing.
        vendor.mock.advance(Duration::from_secs(365 * 86_400));
        vendor.call_tool_ok().await;
        assert_eq!(vendor.mcp_token().await, first_token, "{app}");
        assert_eq!(vendor.token_requests("refresh_token"), 0, "{app}");
    }
    assert_eq!(vendor.status().await.as_deref(), Some("active"), "{app}");

    // Disconnect revokes at the vendor where the registry names where. A
    // user's key is never sent there: it would be one more revocation.
    let last_token = vendor.mcp_token().await;
    let revokes = vendor.app.revocation_url.is_some();
    let disconnected = vendor.disconnect().await;
    assert_eq!(disconnected.status, StatusCode::OK, "{app}");
    assert_eq!(disconnected.json()["vendorGrantRevoked"], revokes, "{app}");
    assert_eq!(
        vendor.mock.recorded().revocations,
        u32::from(revokes),
        "{app}"
    );
    if let Some(key) = &api_key {
        // Only the user can revoke a key, at the vendor; Connect forgets it.
        assert!(vendor.key_reads(key).await, "{app}");
    }
    assert_eq!(
        vendor.vendor_accepts(&last_token).await,
        !revokes,
        "{app}: the vendor's grant ends exactly when Connect revokes it"
    );
    assert_eq!(vendor.status().await, None, "{app}");
    assert_eq!(vendor.export().await.status, StatusCode::NOT_FOUND, "{app}");
    assert_eq!(
        vendor.call_tool().await.status,
        StatusCode::NOT_FOUND,
        "{app}"
    );
}

each_app!(lifecycle:
    autodesk,
    paypal,
    airtable,
    apify,
    apollo,
    attio,
    calendly,
    clickup,
    cloudflare,
    confluence,
    datadog,
    datadog_us5,
    dropbox,
    github,
    gmail,
    google_analytics,
    google_calendar,
    google_docs,
    google_slides,
    google_classroom,
    google_chat,
    google_bigquery,
    google_drive,
    google_forms,
    youtube,
    google_meet,
    google_tasks,
    google_search_console,
    google_sheets,
    grafana,
    granola,
    jira,
    linear,
    mercury,
    meta_ads,
    monday,
    netlify,
    notion,
    posthog,
    quo,
    sentry,
    slack,
    stripe,
    supabase,
    todoist,
    trello,
    typeform,
    webflow,
    klaviyo,
    pipedrive,
    vercel,
    exa,
    float,
    wispr_flow,
    highlevel,
    hubspot,
    coda,
    zendesk,
);

/// Connect records what the user granted, not what it asked for.
async fn granted_scopes(app: &str) {
    let vendor = Harness::start(app).await;
    let profile = &vendor.profile;
    let url = vendor.authorization_url().await;
    let requested: Vec<String> = Url::parse(&url)
        .unwrap()
        .query_pairs()
        // Slack's install asks for the user's scopes as `user_scope`.
        .find(|(name, _)| *name == profile.scopes.requested_in)
        .map(|(_, scope)| {
            scope
                .split(|ch: char| ch.is_whitespace() || ch == ',')
                .filter(|scope| !scope.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    // Where the consent screen has boxes, the user unticks the last one.
    let narrows = profile.scopes.granted == Granted::UserMayNarrow && requested.len() >= 2;
    let mut granted: Vec<&str> = requested.iter().map(String::as_str).collect();
    if narrows {
        granted.pop();
    }
    let back = vendor
        .mock
        .consent(&url, narrows.then_some(granted.as_slice()))
        .await;
    let landed = vendor.callback(&back).await;
    assert!(landed.contains("status=connected"), "{app}: {landed}");

    let expected: BTreeSet<String> = match profile.token.scope_in_response {
        // The vendor doesn't say, so Connect records what it asked for.
        ScopeInResponse::Omitted => vendor.app.scopes.iter().cloned().collect(),
        _ => granted
            .iter()
            .copied()
            .chain(profile.scopes.always_added.iter().map(String::as_str))
            .map(str::to_owned)
            .collect(),
    };
    assert_eq!(
        vendor.scopes().await,
        expected,
        "{app}: the connection's scopes are not what the vendor granted"
    );
}

each_app!(granted_scopes:
    autodesk,
    paypal,
    airtable,
    apify,
    apollo,
    attio,
    calendly,
    clickup,
    cloudflare,
    confluence,
    datadog,
    datadog_us5,
    dropbox,
    github,
    gmail,
    google_analytics,
    google_calendar,
    google_docs,
    google_slides,
    google_classroom,
    google_chat,
    google_bigquery,
    google_drive,
    google_forms,
    youtube,
    google_meet,
    google_tasks,
    google_search_console,
    google_sheets,
    grafana,
    granola,
    jira,
    linear,
    mercury,
    meta_ads,
    monday,
    netlify,
    notion,
    posthog,
    quo,
    sentry,
    slack,
    stripe,
    supabase,
    todoist,
    trello,
    typeform,
    webflow,
    klaviyo,
    pipedrive,
    vercel,
    exa,
    float,
    wispr_flow,
    highlevel,
    hubspot,
    coda,
    zendesk,
);

/// A vendor that is down, or says so, costs at most one export and never
/// the connection. A 5xx is tried again, so one blip costs nothing.
async fn transient_token_errors(app: &str) {
    let vendor = Harness::start(app).await;
    vendor.connect_ok().await;
    let refreshes = || {
        vendor
            .mock
            .recorded()
            .token_requests
            .iter()
            .filter(|(grant_type, _)| grant_type == "refresh_token")
            .count()
    };
    for fault in [
        Fault::TokenUnavailable(503),
        Fault::TokenUnavailable(500),
        Fault::TokenError("server_error".to_owned()),
        Fault::TokenError("temporarily_unavailable".to_owned()),
    ] {
        vendor.expire_access_token().await;
        vendor.mock.fault(fault.clone(), 1);
        let before = refreshes();
        let export = vendor.spend_grant().await;
        let tries = refreshes() - before;
        if export.status == StatusCode::OK {
            assert_eq!(tries, 2, "{app}: {fault:?}: tried again once");
        } else {
            assert!(
                !matches!(fault, Fault::TokenUnavailable(_)),
                "{app}: {fault:?}: a 5xx blip failed the export: {}",
                export.text()
            );
            assert_eq!(
                (export.status, export.error().as_str(), tries),
                (StatusCode::BAD_GATEWAY, "oauth_failed", 1),
                "{app}: {fault:?}: {}",
                export.text()
            );
        }
        assert_eq!(
            vendor.status().await.as_deref(),
            Some("active"),
            "{app}: {fault:?} marked the connection broken"
        );
        // The vendor is back: the same grant refreshes.
        vendor.mcp_token().await;
    }

    // Down for every try a request's refresh has: one 502, and the
    // connection stands.
    let every_try = connect_connections::domain::oauth::REFRESH_PATIENCE
        .backoff
        .len()
        + 1;
    vendor.expire_access_token().await;
    vendor
        .mock
        .fault(Fault::TokenUnavailable(503), every_try as u32);
    let before = refreshes();
    let failed = vendor.spend_grant().await;
    assert_eq!(
        (failed.status, failed.error().as_str(), refreshes() - before),
        (StatusCode::BAD_GATEWAY, "oauth_failed", every_try),
        "{app}: down for every try: {}",
        failed.text()
    );
    assert_eq!(vendor.status().await.as_deref(), Some("active"), "{app}");
    vendor.mcp_token().await;

    // The same through the gateway, where the vendor's 401 starts the refresh.
    if let Some(lifetime) = lifetime(&vendor.profile) {
        vendor.mock.advance(lifetime);
        vendor
            .mock
            .fault(Fault::TokenUnavailable(503), every_try as u32);
        let failed = vendor.call_tool().await;
        assert_eq!(
            (failed.status, failed.error().as_str()),
            (StatusCode::BAD_GATEWAY, "oauth_failed"),
            "{app}: a refresh the vendor could not serve: {}",
            failed.text()
        );
        assert_eq!(vendor.status().await.as_deref(), Some("active"), "{app}");
    }
    vendor.call_tool_ok().await;
}

each_app!(transient_token_errors:
    autodesk,
    paypal,
    airtable,
    apify,
    apollo,
    attio,
    calendly,
    cloudflare,
    confluence,
    datadog,
    datadog_us5,
    dropbox,
    gmail,
    google_analytics,
    google_calendar,
    google_docs,
    google_slides,
    google_classroom,
    google_chat,
    google_bigquery,
    google_drive,
    google_forms,
    youtube,
    google_meet,
    google_tasks,
    google_search_console,
    google_sheets,
    grafana,
    granola,
    jira,
    linear,
    mercury,
    monday,
    netlify,
    notion,
    posthog,
    quo,
    sentry,
    stripe,
    supabase,
    todoist,
    trello,
    typeform,
    webflow,
    klaviyo,
    pipedrive,
    vercel,
    exa,
    float,
    wispr_flow,
    highlevel,
    hubspot,
    coda,
    zendesk,
);

/// The vendor refuses the refresh token, in its own words: the user has to
/// connect again, and Connect stops asking the vendor.
async fn invalid_grant(app: &str) {
    let vendor = Harness::start(app).await;
    vendor.connect_ok().await;
    vendor.expire_access_token().await;
    vendor
        .mock
        .fault(Fault::TokenError("invalid_grant".to_owned()), 1);
    let refused = vendor.spend_grant().await;
    vendor
        .assert_needs_reauth(&refused, "the vendor's invalid_grant")
        .await;
    assert_eq!(vendor.mock.recorded().refreshes, 0, "{app}");
    let asked = vendor.token_requests("refresh_token");
    assert_eq!(asked, 1, "{app}: the refusal has to be the vendor's");

    let again = vendor.spend_grant().await;
    vendor.assert_needs_reauth(&again, "a second export").await;
    let through_gateway = vendor.call_tool().await;
    vendor
        .assert_needs_reauth(&through_gateway, "the gateway")
        .await;
    assert_eq!(
        vendor.token_requests("refresh_token"),
        asked,
        "{app}: Connect kept refreshing a grant the vendor refused"
    );

    // Connecting again mends it.
    vendor.connect_ok().await;
    assert_eq!(vendor.status().await.as_deref(), Some("active"), "{app}");
    vendor.mcp_token().await;
    vendor.call_tool_ok().await;
}

each_app!(invalid_grant:
    autodesk,
    paypal,
    airtable,
    apify,
    apollo,
    attio,
    calendly,
    cloudflare,
    confluence,
    datadog,
    datadog_us5,
    dropbox,
    gmail,
    google_analytics,
    google_calendar,
    google_docs,
    google_slides,
    google_classroom,
    google_chat,
    google_bigquery,
    google_drive,
    google_forms,
    youtube,
    google_meet,
    google_tasks,
    google_search_console,
    google_sheets,
    grafana,
    granola,
    jira,
    linear,
    mercury,
    monday,
    netlify,
    notion,
    posthog,
    quo,
    sentry,
    stripe,
    supabase,
    todoist,
    trello,
    typeform,
    webflow,
    klaviyo,
    pipedrive,
    vercel,
    exa,
    float,
    wispr_flow,
    highlevel,
    hubspot,
    coda,
    zendesk,
);

/// A key the vendor refuses, or one that can't be the vendor's, is refused on
/// Connect's key page: the page again, with a 400, and no consent asked. The
/// right key then goes on to the vendor's consent.
async fn wrong_api_key(app: &str) {
    let vendor = Harness::start(app).await;
    let key = vendor.mock.api_key().unwrap();
    let prefix = vendor.profile.api_key.as_ref().unwrap().prefix.clone();
    let path = vendor.connect_path(USER).await;
    let page = vendor.browse(&path).await;
    assert_eq!(page.status, StatusCode::OK, "{app}: the API key page");
    assert!(asks_for_api_key(&page.text()), "{app}: {}", page.text());

    let refused = vendor
        .submit(
            &path,
            &Harness::api_key_form(&format!("{prefix}not-the-key")),
        )
        .await;
    assert_eq!(
        refused.status,
        StatusCode::BAD_REQUEST,
        "{app}: a key the vendor refused: {}",
        refused.text()
    );
    assert!(asks_for_api_key(&refused.text()), "{app}");
    assert_eq!(vendor.mock.recorded().api_key_requests, 1, "{app}");

    // Without the vendor's prefix it never reaches the vendor.
    let refused = vendor
        .submit(&path, &Harness::api_key_form("not-a-key"))
        .await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{app}");
    assert!(asks_for_api_key(&refused.text()), "{app}");
    assert_eq!(vendor.mock.recorded().api_key_requests, 1, "{app}");
    assert_eq!(vendor.mock.recorded().authorizations, 0, "{app}");
    assert_eq!(vendor.status().await, None, "{app}");

    // Pasted with the whitespace a copy brings along, the right key works.
    let accepted = vendor
        .submit(&path, &Harness::api_key_form(&format!(" {key}\n")))
        .await;
    let onward = accepted.location();
    assert!(
        onward.starts_with(&vendor.mock.authorization_url()),
        "{app}: the right key went on to {onward:?}: {} {}",
        accepted.status,
        accepted.text()
    );
    let back = vendor.mock.consent(&onward, None).await;
    assert!(
        vendor.callback(&back).await.contains("status=connected"),
        "{app}"
    );
    assert_eq!(vendor.export_ok().await, key, "{app}");
}

each_app!(wrong_api_key: granola);

/// Google refuses a refresh token issued to another of Connect's OAuth
/// clients with unauthorized_client. Dev's Drive grant hit this on
/// 2026-11-11 after its client changed, and Connect answered 5xx: the user
/// has to connect again, so it is needs_reauth like any dead grant.
#[tokio::test]
async fn a_grant_from_another_client_needs_reauth() {
    let vendor = Harness::start("google_drive").await;
    vendor.connect_ok().await;
    vendor.expire_access_token().await;
    vendor
        .mock
        .fault(Fault::TokenError("unauthorized_client".to_owned()), 1);
    let refused = vendor.export().await;
    vendor
        .assert_needs_reauth(&refused, "Google's unauthorized_client")
        .await;
    let through_gateway = vendor.call_tool().await;
    vendor
        .assert_needs_reauth(&through_gateway, "the gateway")
        .await;
    assert_eq!(
        vendor.token_requests("refresh_token"),
        1,
        "Connect kept refreshing a grant the vendor refused"
    );
}

/// The user removes the app at the vendor. Nothing tells Connect: it finds
/// out from the vendor's 401, and from the refresh that fails after it.
async fn revoked_at_the_vendor(app: &str) {
    let vendor = Harness::start(app).await;
    vendor.connect_ok().await;
    vendor.call_tool_ok().await;

    vendor.mock.fault(Fault::RevokeAll, 1);
    let refused = vendor.call_tool().await;
    vendor
        .assert_needs_reauth(&refused, "a call after the vendor revoked the grant")
        .await;
    assert_eq!(vendor.mock.recorded().refreshes, 0, "{app}");
    if !refreshes(&vendor.profile) {
        assert_eq!(
            vendor.token_requests("refresh_token"),
            0,
            "{app}: there is no refresh token to try"
        );
    }
    // A user's key sits apart from the MCP grant the vendor revoked.
    if vendor.mock.api_key().is_none() {
        let exported = vendor.export().await;
        vendor.assert_needs_reauth(&exported, "export").await;
    }

    vendor.connect_ok().await;
    vendor.call_tool_ok().await;
}

each_app!(revoked_at_the_vendor:
    autodesk,
    paypal,
    airtable,
    apify,
    apollo,
    attio,
    calendly,
    clickup,
    cloudflare,
    confluence,
    datadog,
    datadog_us5,
    dropbox,
    github,
    gmail,
    google_analytics,
    google_calendar,
    google_docs,
    google_slides,
    google_classroom,
    google_chat,
    google_bigquery,
    google_drive,
    google_forms,
    youtube,
    google_meet,
    google_tasks,
    google_search_console,
    google_sheets,
    grafana,
    granola,
    jira,
    linear,
    mercury,
    meta_ads,
    monday,
    netlify,
    notion,
    posthog,
    quo,
    sentry,
    slack,
    stripe,
    supabase,
    todoist,
    trello,
    typeform,
    webflow,
    klaviyo,
    pipedrive,
    vercel,
    exa,
    float,
    wispr_flow,
    highlevel,
    hubspot,
    coda,
    zendesk,
);

/// A rotating vendor and a lost write: Connect holds the refresh token it
/// already used. Inside the vendor's grace period that still works; after
/// it, the vendor takes the reuse for theft and ends the grant.
async fn reused_refresh_token(app: &str) {
    let vendor = Harness::start(app).await;
    let grace = Duration::from_secs(vendor.profile.token.rotation_grace_seconds);
    vendor.connect_ok().await;
    let used = vendor.stored_refresh_token().await;
    vendor.expire_access_token().await;
    vendor.export_ok().await;
    let successor = vendor.stored_refresh_token().await;
    assert_ne!(successor, used, "{app}");

    let hold_used_token = || {
        vendor.rewrite_grant(|grant| {
            grant.refresh_token = used.clone();
            grant.expires_at = Some(Utc::now() - chrono::Duration::seconds(1));
        })
    };
    if !grace.is_zero() {
        hold_used_token().await;
        vendor.export_ok().await;
        assert_eq!(
            vendor.stored_refresh_token().await,
            successor,
            "{app}: inside the grace period the used token answers with its successor"
        );
        assert_eq!(vendor.status().await.as_deref(), Some("active"), "{app}");
    }

    vendor.mock.advance(grace + Duration::from_secs(1));
    hold_used_token().await;
    let refused = vendor.export().await;
    vendor
        .assert_needs_reauth(&refused, "a refresh token reused after its grace period")
        .await;
}

each_app!(reused_refresh_token:
    autodesk,
    airtable,
    apollo,
    calendly,
    confluence,
    jira,
    linear,
    monday,
    notion,
    quo,
    todoist,
    trello,
    typeform,
    vercel,
    highlevel,
    coda,
    wispr_flow,
    zendesk,
);

/// The vendor's rate limit reaches the gateway's caller as the vendor sent
/// it, and is not taken for a broken connection or a stale token.
async fn rate_limit(app: &str) {
    let vendor = Harness::start_rate_limited(app).await;
    let profile = &vendor.profile;
    vendor.connect_ok().await;

    // The vendor's own window, where a test can fill it.
    let fillable = profile
        .api
        .rate_limit
        .as_ref()
        .filter(|limit| limit.requests <= FILLABLE_WINDOW);
    if let Some(limit) = fillable {
        for _ in 0..limit.requests {
            vendor.call_tool_ok().await;
        }
        let limited = vendor.call_tool().await;
        vendor.assert_rate_limited(&limited);
        assert_eq!(vendor.mock.recorded().rate_limited, 1, "{app}");
        vendor
            .mock
            .advance(Duration::from_secs(limit.window_seconds));
        vendor.call_tool_ok().await;
    }

    let before = vendor.mock.recorded().rate_limited;
    vendor.mock.fault(Fault::RateLimitNow, 1);
    let limited = vendor.call_tool().await;
    vendor.assert_rate_limited(&limited);
    assert_eq!(vendor.mock.recorded().rate_limited, before + 1, "{app}");

    assert_eq!(vendor.status().await.as_deref(), Some("active"), "{app}");
    assert_eq!(
        vendor.token_requests("refresh_token"),
        0,
        "{app}: a rate limit is not a reason to refresh"
    );
    vendor.call_tool_ok().await;
    vendor.export_ok().await;
}

each_app!(rate_limit:
    autodesk,
    paypal,
    airtable,
    apify,
    apollo,
    attio,
    calendly,
    clickup,
    cloudflare,
    confluence,
    datadog,
    datadog_us5,
    dropbox,
    github,
    gmail,
    google_analytics,
    google_calendar,
    google_docs,
    google_slides,
    google_classroom,
    google_chat,
    google_bigquery,
    google_drive,
    google_forms,
    youtube,
    google_meet,
    google_tasks,
    google_search_console,
    google_sheets,
    grafana,
    granola,
    jira,
    linear,
    mercury,
    meta_ads,
    monday,
    netlify,
    notion,
    posthog,
    quo,
    sentry,
    slack,
    stripe,
    supabase,
    todoist,
    trello,
    typeform,
    webflow,
    klaviyo,
    pipedrive,
    vercel,
    exa,
    float,
    wispr_flow,
    highlevel,
    hubspot,
    coda,
    zendesk,
);

/// A caller can only back off for as long as the vendor asks if the
/// vendor's headers reach it. The gateway forwards the status and the body,
/// and of the headers only `Content-Type` and `Mcp-Session-Id`.
#[tokio::test]
async fn rate_limit_headers_reach_the_caller() {
    let mut dropped = Vec::new();
    for (app, profile) in profiles() {
        let headers = profile
            .api
            .rate_limit
            .as_ref()
            .map(|limit| limit.headers.clone())
            .unwrap_or_default();
        if headers.is_empty() || profile.discovery.api_only {
            continue;
        }
        let vendor = Harness::start(&app).await;
        // An app that can't connect has its own ignored cases.
        if connect_outcome(&vendor.connect(None).await) != "active" {
            continue;
        }
        vendor.mock.fault(Fault::RateLimitNow, 1);
        let limited = vendor.call_tool().await;
        vendor.assert_rate_limited(&limited);
        for name in headers.keys() {
            if !limited.headers.contains_key(name.as_str()) {
                dropped.push(format!("{app}: {name}"));
            }
        }
    }
    assert!(
        dropped.is_empty(),
        "the gateway dropped the vendor's rate-limit headers:\n  {}",
        dropped.join("\n  ")
    );
}

/// The vendor forgets the client Connect registered. Connect finds out at
/// the authorization endpoint, before the user does, and registers again.
async fn forgotten_dcr_client(app: &str) {
    let vendor = Harness::start(app).await;
    vendor.connect_ok().await;
    assert_eq!(
        vendor.mock.recorded().registrations,
        1,
        "{app}: Connect registers once and keeps the client"
    );
    let client_of = |url: &str| {
        Url::parse(url)
            .unwrap()
            .query_pairs()
            .find(|(name, _)| name == "client_id")
            .map(|(_, id)| id.into_owned())
    };
    let first_client = client_of(&vendor.authorization_url().await);

    vendor.mock.fault(Fault::ForgetClients, 1);
    let url = vendor.authorization_url_for("user-b").await;
    assert_eq!(vendor.mock.recorded().registrations, 2, "{app}");
    assert_ne!(client_of(&url), first_client, "{app}");
    let back = vendor.mock.consent(&url, None).await;
    let landed = vendor.callback(&back).await;
    assert!(landed.contains("status=connected"), "{app}: {landed}");
    // Was a bug: invalid_client on an old DCR grant returned 502 indefinitely.
    if app == "supabase" {
        vendor.expire_access_token().await;
        let refused = vendor.export().await;
        vendor
            .assert_needs_reauth(&refused, "the vendor forgot the old DCR client")
            .await;
    }

    // The new client is kept in its turn.
    let url = vendor.authorization_url_for("user-c").await;
    let back = vendor.mock.consent(&url, None).await;
    assert!(vendor.callback(&back).await.contains("status=connected"));
    assert_eq!(vendor.mock.recorded().registrations, 2, "{app}");
}

each_app!(forgotten_dcr_client:
    paypal,
    airtable,
    attio,
    calendly,
    clickup,
    datadog,
    datadog_us5,
    mercury,
    netlify,
    quo,
    stripe,
    supabase,
    webflow,
    coda,
);

// Slack's combined install: the user's token is the connection's grant, and
// the bot beside it is the profile's, with its team and the user's Slack id.
#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "test reads its isolated database"
)]
async fn slacks_install_stores_its_bot_beside_the_users_grant() {
    let vendor = Harness::start("slack").await;
    vendor.connect_ok().await;
    let (connection_id, grant) = vendor.stored_grant().await;
    assert!(vendor.vendor_accepts(&grant.access_token).await);
    let extra = &vendor.profile.token.extra_fields;
    assert_ne!(
        Some(grant.access_token.as_str()),
        extra["access_token"].as_str()
    );
    let (team_id, slack_user_id): (String, String) =
        sqlx::query_as("SELECT team_id, slack_user_id FROM slack_bots WHERE connection_id = $1")
            .bind(connection_id)
            .fetch_one(vendor.database.pool())
            .await
            .unwrap();
    assert_eq!(Some(team_id.as_str()), extra["team"]["id"].as_str());
    assert_eq!(
        Some(slack_user_id.as_str()),
        extra["authed_user"]["id"].as_str()
    );
    assert_eq!(vendor.disconnect().await.status, StatusCode::OK);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM slack_bots")
        .fetch_one(vendor.database.pool())
        .await
        .unwrap();
    assert_eq!(left, 0);
}

// Was a bug: replacing a DCR client discarded the secret still needed by old grants.
#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "test reads its isolated database"
)]
async fn old_confidential_dcr_client_refreshes_after_replacement() {
    let vendor = Harness::start("supabase").await;
    vendor.connect_ok().await;
    let (issuer, client_id): (String, String) = sqlx::query_as(
        "SELECT oauth_issuer, oauth_client_id FROM connections WHERE external_user_id = $1",
    )
    .bind(USER)
    .fetch_one(vendor.database.pool())
    .await
    .unwrap();
    let repository = PostgresRepository::new(vendor.database.pool().clone());
    let mut locked = repository
        .lock_client(
            &issuer,
            &format!("{PUBLIC_URL}/v1/oauth/callback"),
            &vendor.app.scopes.join(" "),
        )
        .await
        .unwrap();
    let old = locked.get().await.unwrap().unwrap();
    assert_eq!(old.id, client_id);
    assert!(old.secret.is_some());
    locked
        .upsert(OAuthClientRecord {
            id: "replacement-client".into(),
            secret: old.secret,
        })
        .await
        .unwrap();
    locked.commit().await.unwrap();
    vendor.expire_access_token().await;
    vendor.export_ok().await;
}

/// Another customer of the same Connect: its id and key.
async fn second_customer(vendor: &Harness) -> (Uuid, String) {
    let repository = PostgresRepository::new(vendor.database.pool().clone());
    let key = repository
        .create_customer_with_origins("Other", &[CUSTOMER_ORIGIN.to_owned()])
        .await
        .unwrap();
    let customer_id = repository.authenticate(&key).await.unwrap();
    (customer_id, key.as_str().to_owned())
}

/// The customer with `key` connects `user`, and `vendor_user` consents at
/// the vendor: Connect's authorization URL, and the vendor's redirect back.
async fn connect_as(vendor: &Harness, key: &str, user: &str, vendor_user: &str) -> (Url, Url) {
    let app = vendor.id();
    let session = vendor
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/connect-sessions")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"external_user_id": user, "app_id": app, "redirect_url": REDIRECT_URL})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await;
    assert_eq!(session.status, StatusCode::OK, "{app}: connect session");
    let connect_url = Url::parse(session.json()["connect_url"].as_str().unwrap()).unwrap();
    let mut page = vendor.browse(connect_url.path()).await;
    if let Some(api_key) = vendor.mock.api_key() {
        assert_eq!(page.status, StatusCode::OK, "{app}: the API key page");
        page = vendor
            .submit(connect_url.path(), &Harness::api_key_form(&api_key))
            .await;
    }
    assert!(
        page.status == StatusCode::SEE_OTHER || page.onward().is_some(),
        "{app}: {} {}",
        page.status,
        page.text()
    );
    let authorization = page.location();
    let back = vendor
        .mock
        .try_consent_as(vendor_user, &authorization, None)
        .await
        .unwrap_or_else(|reason| panic!("{app}: the vendor showed an error page: {reason}"));
    let back = Url::parse(&back).unwrap();
    let answer = vendor
        .browse(&format!(
            "{}?{}",
            back.path(),
            back.query().unwrap_or_default()
        ))
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{app}: callback");
    assert!(
        answer.location().contains("status=connected"),
        "{app}: connecting ended at {}",
        answer.location()
    );
    (Url::parse(&authorization).unwrap(), back)
}

fn query_value(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

/// The user's connection to the harness's app, as its customer sees it.
async fn connection_as(vendor: &Harness, key: &str, user: &str) -> Value {
    let answer = vendor
        .send(
            Request::builder()
                .uri(format!("/v1/users/{user}/connections"))
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(
        answer.status,
        StatusCode::OK,
        "{}: connections",
        vendor.id()
    );
    answer.json()[0].clone()
}

/// A tool call through the gateway for the customer's user.
async fn call_tool_as(vendor: &Harness, key: &str, user: &str) -> Answer {
    vendor
        .send(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/v1/users/{user}/mcp/{}", vendor.id()))
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ACCEPT, "application/json, text/event-stream")
                .body(Body::from(
                    rpc(
                        "tools/call",
                        json!({"name": "mock_search", "arguments": {"query": "launch"}}),
                    )
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
}

// workers-oauth-provider revokes a vendor user's older grants to the same
// client on a new consent. Each customer has its own client, so another
// customer's consent leaves this one's grant alone.
#[tokio::test]
async fn customers_consenting_the_same_vendor_user_keep_their_own_cimd_grants() {
    let vendor = Harness::start_isolated("granola", ConsentRevokes::ClientGrants).await;
    let (other_id, other_key) = second_customer(&vendor).await;
    let (first, _) = connect_as(&vendor, &vendor.key, USER, "vendor-user-1").await;
    let (second, _) = connect_as(&vendor, &other_key, USER, "vendor-user-1").await;

    let client = |id: Uuid| {
        format!(
            "{PUBLIC_URL}/v1/oauth/clients/{}/client-metadata.json",
            connect_connections::domain::oauth::client_partition(id)
        )
    };
    assert_eq!(
        query_value(&first, "client_id"),
        Some(client(vendor.customer_id))
    );
    assert_eq!(query_value(&second, "client_id"), Some(client(other_id)));
    // The callback stays the shared one: it is in every document.
    for url in [&first, &second] {
        assert_eq!(
            query_value(url, "redirect_uri").as_deref(),
            Some(format!("{PUBLIC_URL}/v1/oauth/callback").as_str())
        );
    }

    vendor.call_tool_ok().await;
    assert!(
        call_tool_as(&vendor, &other_key, USER)
            .await
            .is_rpc_success()
    );
    vendor.age_grant().await;
    vendor.mcp_token().await;
    vendor.call_tool_ok().await;
    assert_eq!(vendor.status().await.as_deref(), Some("active"));
    assert_eq!(
        connection_as(&vendor, &other_key, USER).await["status"],
        "active"
    );
}

#[tokio::test]
async fn customers_consenting_the_same_vendor_user_get_their_own_dcr_clients() {
    let vendor = Harness::start_isolated("attio", ConsentRevokes::ClientGrants).await;
    let (other_id, other_key) = second_customer(&vendor).await;
    let (first, first_back) = connect_as(&vendor, &vendor.key, USER, "vendor-user-1").await;
    let (second, second_back) = connect_as(&vendor, &other_key, USER, "vendor-user-1").await;

    assert_eq!(vendor.mock.recorded().registrations, 2);
    assert_ne!(
        query_value(&first, "client_id"),
        query_value(&second, "client_id")
    );
    for (id, url, back) in [
        (vendor.customer_id, &first, &first_back),
        (other_id, &second, &second_back),
    ] {
        let callback = format!(
            "{PUBLIC_URL}/v1/oauth/callback/{}",
            connect_connections::domain::oauth::client_partition(id)
        );
        assert_eq!(query_value(url, "redirect_uri"), Some(callback.clone()));
        assert_eq!(
            format!("{}{}", back.origin().ascii_serialization(), back.path()),
            callback
        );
    }
    // The mock refuses an exchange whose redirect_uri differs from the
    // authorization's: both connected, so each exchange sent its own.
    assert_eq!(vendor.mock.recorded().code_exchanges, 2);

    vendor.call_tool_ok().await;
    assert!(
        call_tool_as(&vendor, &other_key, USER)
            .await
            .is_rpc_success()
    );
    vendor.age_grant().await;
    vendor.export_ok().await;
    assert_eq!(vendor.status().await.as_deref(), Some("active"));
    assert_eq!(
        connection_as(&vendor, &other_key, USER).await["status"],
        "active"
    );
}

// Two users of one customer share its client, so the vendor ends the first
// one's grant when the same vendor user consents for the second. Connect
// can't stop that; it says so.
#[tokio::test]
async fn a_second_user_of_one_customer_on_the_same_vendor_user_replaces_the_first() {
    for app in ["granola", "attio"] {
        let vendor = Harness::start_isolated(app, ConsentRevokes::ClientGrants).await;
        let key = vendor.key.clone();
        connect_as(&vendor, &key, "user-1", "vendor-user-1").await;
        connect_as(&vendor, &key, "user-2", "vendor-user-1").await;

        let first = connection_as(&vendor, &key, "user-1").await;
        assert_eq!(first["status"], "needs_reauth", "{app}: {first}");
        assert_eq!(first["reauthReason"], "replaced_by_new_consent", "{app}");
        let refused = call_tool_as(&vendor, &key, "user-1").await;
        assert_eq!(
            (refused.status, refused.error().as_str()),
            (StatusCode::CONFLICT, "needs_reauth"),
            "{app}: {}",
            refused.text()
        );
        let second = connection_as(&vendor, &key, "user-2").await;
        assert_eq!(second["status"], "active", "{app}");
        assert!(second.get("reauthReason").is_none(), "{app}: {second}");
        assert!(call_tool_as(&vendor, &key, "user-2").await.is_rpc_success());

        // Another vendor user's consent ends nobody's grant.
        connect_as(&vendor, &key, "user-3", "vendor-user-2").await;
        assert_eq!(
            connection_as(&vendor, &key, "user-2").await["status"],
            "active",
            "{app}"
        );
        assert!(call_tool_as(&vendor, &key, "user-2").await.is_rpc_success());

        // Consenting again brings the first back, clears why it was
        // marked, and replaces the second in its turn.
        connect_as(&vendor, &key, "user-1", "vendor-user-1").await;
        let first = connection_as(&vendor, &key, "user-1").await;
        assert_eq!(first["status"], "active", "{app}");
        assert!(first.get("reauthReason").is_none(), "{app}: {first}");
        assert!(call_tool_as(&vendor, &key, "user-1").await.is_rpc_success());
        let second = connection_as(&vendor, &key, "user-2").await;
        assert_eq!(second["reauthReason"], "replaced_by_new_consent", "{app}");
        assert_eq!(
            connection_as(&vendor, &key, "user-3").await["status"],
            "active",
            "{app}"
        );
    }
}

// An app only suspected of revoking (workers-oauth-provider's fingerprint,
// default unknown) gets a client per customer too, but Connect marks nothing:
// the vendor may well keep both grants.
#[tokio::test]
async fn an_unverified_app_gets_a_client_per_customer_and_marks_nothing() {
    for app in ["granola", "attio"] {
        let vendor = Harness::start_isolated(app, ConsentRevokes::UnverifiedClientGrants).await;
        let (other_id, other_key) = second_customer(&vendor).await;
        let (first, _) = connect_as(&vendor, &vendor.key, USER, "vendor-user-1").await;
        let (second, _) = connect_as(&vendor, &other_key, USER, "vendor-user-1").await;
        assert_ne!(
            query_value(&first, "client_id"),
            query_value(&second, "client_id"),
            "{app}"
        );
        let partition = connect_connections::domain::oauth::client_partition(other_id);
        let named = format!(
            "{}{}",
            query_value(&second, "client_id").unwrap_or_default(),
            query_value(&second, "redirect_uri").unwrap_or_default()
        );
        assert!(named.contains(&partition), "{app}: {named}");

        let key = vendor.key.clone();
        connect_as(&vendor, &key, "user-2", "vendor-user-1").await;
        for user in [USER, "user-2"] {
            let connection = connection_as(&vendor, &key, user).await;
            assert_eq!(connection["status"], "active", "{app}: {user}");
            assert!(
                connection.get("reauthReason").is_none(),
                "{app}: {connection}"
            );
            assert!(
                call_tool_as(&vendor, &key, user).await.is_rpc_success(),
                "{app}: {user}"
            );
        }
    }
}

// An app whose vendor leaves older grants keeps the deployment's one client.
#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "test reads its isolated database"
)]
async fn an_app_that_keeps_older_grants_shares_one_client() {
    let vendor = Harness::start("granola").await;
    assert!(vendor.app.consent_revokes.is_none());
    let (_, other_key) = second_customer(&vendor).await;
    let (first, first_back) = connect_as(&vendor, &vendor.key, USER, "vendor-user-1").await;
    let (second, _) = connect_as(&vendor, &other_key, USER, "vendor-user-1").await;
    let shared = format!("{PUBLIC_URL}/v1/oauth/client-metadata.json");
    assert_eq!(query_value(&first, "client_id"), Some(shared.clone()));
    assert_eq!(query_value(&second, "client_id"), Some(shared));
    assert_eq!(first_back.path(), "/v1/oauth/callback");
    // The MCP grants' rows: a user's key, where the app takes one, has its own.
    let accounts: Vec<Option<String>> =
        sqlx::query_scalar("SELECT vendor_account FROM connections WHERE app_id = $1")
            .bind(vendor.id())
            .fetch_all(vendor.database.pool())
            .await
            .unwrap();
    assert_eq!(accounts, [None, None]);
}

/// One scripted life, the same for every app: each step, and the outcome
/// the apps agree on.
const SEQUENCE: &[(&str, &str)] = &[
    ("connect", "active"),
    ("export", "active"),
    ("tools/list", "active"),
    ("tools/call", "active"),
    ("export once the token is due", "active"),
    ("export while the vendor is down", "error: 502 oauth_failed"),
    ("export once the vendor is back", "active"),
    ("tools/call after the vendor revokes", "needs_reauth"),
    ("connect again", "active"),
    ("tools/call at the rate limit", "error: 429"),
    ("tools/call after the limit", "active"),
    ("export after disconnect", "gone"),
];

/// Where an app's profile says its outcome for a step differs: the outcome,
/// and the profile field that explains it.
fn quirk(profile: &Profile, step: &str) -> Option<(String, &'static str)> {
    match step {
        "export while the vendor is down" if !refreshes(profile) => Some((
            "active".to_owned(),
            "token.refresh = none: there is no refresh for the vendor to fail",
        )),
        "tools/call at the rate limit" if profile.discovery.api_only => Some((
            "error: tool".to_owned(),
            "discovery.api_only: Connect's own MCP server reports the API's limit as a tool error",
        )),
        "tools/call at the rate limit" => profile
            .api
            .rate_limit
            .as_ref()
            .filter(|limit| limit.status != 429)
            .map(|limit| (format!("error: {}", limit.status), "api.rate_limit.status")),
        _ => None,
    }
}

/// How a connect flow ended, from the customer page it landed on.
fn connect_outcome(landed: &str) -> String {
    let query: HashMap<String, String> = Url::parse(landed)
        .map(|url| url.query_pairs().into_owned().collect())
        .unwrap_or_default();
    match query.get("status").map(String::as_str) {
        Some("connected") => "active".to_owned(),
        _ => format!(
            "error: {}",
            query.get("reason").map_or("unknown", String::as_str)
        ),
    }
}

/// How one of Connect's answers classifies: `active`, `needs_reauth`,
/// `gone`, or the kind of error.
fn outcome(answer: &Answer) -> String {
    let body = answer.json();
    // Connect's own error bodies: the gateway's carry `app_id`, the API's
    // are an `error` code and nothing else.
    let ours = body.get("app_id").is_some()
        || body
            .as_object()
            .is_some_and(|fields| fields.len() == 1 && body["error"].is_string());
    match (answer.status.as_u16(), answer.error().as_str()) {
        (200, _) if body["result"]["isError"] == true => "error: tool".to_owned(),
        (200, _) if body.get("error").is_some() => "error: rpc".to_owned(),
        (200, _) => "active".to_owned(),
        (409, "needs_reauth") => "needs_reauth".to_owned(),
        (404, "not_found") => "gone".to_owned(),
        // Connect's own error, by its code; a vendor's, passed through, by
        // its status alone.
        (status, code) if ours => format!("error: {status} {code}"),
        (status, _) => format!("error: {status}"),
    }
}

async fn run_sequence(app: &str) -> Vec<String> {
    let vendor = Harness::start(app).await;
    let mut outcomes = Vec::with_capacity(SEQUENCE.len());
    outcomes.push(connect_outcome(&vendor.connect(None).await));
    outcomes.push(outcome(&vendor.export().await));
    outcomes.push(outcome(&vendor.mcp("tools/list", json!({})).await));
    outcomes.push(outcome(&vendor.call_tool().await));
    // An app whose export is the user's key spends its MCP grant through
    // the gateway instead.
    if outcomes[0] == "active" {
        vendor.expire_access_token().await;
    }
    outcomes.push(outcome(&vendor.spend_grant().await));
    if outcomes[0] == "active" {
        vendor.expire_access_token().await;
    }
    if refreshes(&vendor.profile) {
        // Down for all three tries.
        vendor.mock.fault(
            Fault::TokenUnavailable(503),
            connect_connections::domain::oauth::REFRESH_PATIENCE
                .backoff
                .len() as u32
                + 1,
        );
    }
    outcomes.push(outcome(&vendor.spend_grant().await));
    outcomes.push(outcome(&vendor.spend_grant().await));
    vendor.mock.fault(Fault::RevokeAll, 1);
    outcomes.push(outcome(&vendor.call_tool().await));
    outcomes.push(connect_outcome(&vendor.connect(None).await));
    vendor.mock.fault(Fault::RateLimitNow, 1);
    outcomes.push(outcome(&vendor.call_tool().await));
    outcomes.push(outcome(&vendor.call_tool().await));
    vendor.disconnect().await;
    outcomes.push(outcome(&vendor.export().await));
    outcomes
}

/// An API connector's read in the shared scenarios: its tool, the tool's
/// arguments, and the API path the tool reads, which the mock serves.
fn api_read(app: &str) -> (&'static str, Value, &'static str) {
    match app {
        "google_tasks" => ("list_task_lists", json!({}), "/tasks/v1/users/@me/lists"),
        "google_forms" => ("list_forms", json!({}), "/drive/v3/files"),
        "youtube" => ("list_my_channels", json!({}), "/youtube/v3/channels"),
        "slack" => ("list_channels", json!({}), "/api/conversations.list"),
        "autodesk" => ("list_hubs", json!({}), "/project/v1/hubs"),
        // The connector reads the location from the token, so the mock's
        // HighLevel tokens are Location JWTs; any location id reads.
        "highlevel" => ("list_locations", json!({}), "/locations/mock-location-1"),
        "google_meet" => (
            "list_conference_records",
            json!({}),
            "/v2/conferenceRecords",
        ),
        _ => (
            "get_file_metadata",
            json!({"fileId": "mock-doc-1"}),
            "/drive/v3/files",
        ),
    }
}

/// Runs the sequence over `apps` and holds every outcome to the agreed one,
/// or to the one the app's profile explains. Prints the table on failure.
async fn assert_same_outcomes(apps: Vec<(String, Profile)>) {
    use futures::StreamExt as _;
    // A few apps at a time: each has its own database, and every app at once
    // is more connections than CI's Postgres takes. Each run is its own task
    // on its own worker: a test database's drop blocks its thread, and runs
    // polled together on one task froze mid-handshake until Postgres timed
    // them out.
    let runs: Vec<Vec<String>> = futures::stream::iter(apps.iter().map(|(app, _)| {
        let app = app.clone();
        tokio::spawn(async move { run_sequence(&app).await })
    }))
    .buffered(4)
    .map(|run| run.expect("an app's sequence panicked"))
    .collect()
    .await;
    let mut table = String::new();
    let mut notes = Vec::new();
    let mut disagreements = 0;
    for (index, (step, agreed)) in SEQUENCE.iter().enumerate() {
        table.push_str(&format!("{:>2}. {step}: {agreed}\n", index + 1));
    }
    for ((app, profile), outcomes) in apps.iter().zip(&runs) {
        let mut row = format!("{app:<22}");
        for (index, ((step, agreed), outcome)) in SEQUENCE.iter().zip(outcomes).enumerate() {
            let explained = quirk(profile, step);
            let expected = explained
                .as_ref()
                .map_or(*agreed, |(expected, _)| expected.as_str());
            let mark = if outcome != expected {
                disagreements += 1;
                notes.push(format!(
                    "! {app}, step {} ({step}): {outcome}, expected {expected}",
                    index + 1
                ));
                "!"
            } else if let Some((_, field)) = &explained {
                notes.push(format!(
                    "* {app}, step {} ({step}): {outcome}, by its profile's {field}",
                    index + 1
                ));
                "*"
            } else {
                ""
            };
            row.push_str(&format!(" {:>2}:{outcome}{mark}", index + 1));
        }
        table.push_str(&row);
        table.push('\n');
    }
    assert!(
        disagreements == 0,
        "{disagreements} outcomes differ with no profile quirk to explain them (!):\n{table}{}",
        notes.join("\n")
    );
}

/// Differential across profiles: the same life, the same outcomes, except
/// where a profile declares the quirk that explains the difference.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_same_sequence_ends_the_same_for_every_app() {
    assert_same_outcomes(profiles().into_iter().collect()).await;
}

/// `text` with every URL's origin taken off, so a vendor's document and the
/// mock's compare by path.
fn without_origins(text: &str) -> String {
    let mut stripped = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        let after_scheme = rest
            .strip_prefix("https://")
            .or_else(|| rest.strip_prefix("http://"));
        if let Some(after) = after_scheme {
            let end = after
                .find(|ch: char| {
                    matches!(ch, '/' | '?' | '#' | '"' | '\'' | ',' | ';') || ch.is_whitespace()
                })
                .unwrap_or(after.len());
            rest = &after[end..];
        } else {
            stripped.push(next);
            rest = &rest[next.len_utf8()..];
        }
    }
    stripped
}

fn json_without_origins(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(without_origins(text)),
        Value::Array(values) => values.iter().map(json_without_origins).collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(key, value)| (key.clone(), json_without_origins(value)))
            .collect(),
        other => other.clone(),
    }
}

async fn fetch(request: reqwest::RequestBuilder) -> Answer {
    let response = request.send().await.unwrap();
    Answer {
        status: response.status(),
        headers: response.headers().clone(),
        body: response.bytes().await.unwrap(),
    }
}

/// Calibration: what the mock publishes is what the vendor published when
/// `metadata.json` was recorded, on the mock's origin.
async fn calibrated_discovery(app: &str) {
    let profile = profile(app);
    let observed = observation(app, "metadata.json");
    let mock = MockVendor::start(profile.clone()).await;
    let origin = mock.uri();
    let http = reqwest::Client::new();
    let path_of = |url: &Value| {
        let url = Url::parse(url.as_str().unwrap_or_default())
            .unwrap_or_else(|error| panic!("{app}: metadata.json: {url} is not a URL: {error}"));
        url.path().trim_end_matches('/').to_owned()
    };

    let server = &observed["authorization_server"];
    let served = fetch(http.get(format!(
        "{origin}/.well-known/oauth-authorization-server{}",
        path_of(&server["issuer"])
    )))
    .await;
    assert_eq!(served.status, StatusCode::OK, "{app}: server metadata");
    let served = served.json();
    assert_eq!(
        json_without_origins(&served),
        json_without_origins(server),
        "{app}: the mock's authorization-server metadata is not the recorded one"
    );
    for (name, value) in served.as_object().into_iter().flatten() {
        if name == "issuer" || name.ends_with("_endpoint") {
            let url = value.as_str().unwrap_or_default();
            assert!(url.starts_with(&origin), "{app}: {name} is {url}");
        }
    }
    assert_eq!(served["authorization_endpoint"], mock.authorization_url());
    assert_eq!(served["token_endpoint"], mock.token_url());
    if let Some(revocation) = served.get("revocation_endpoint") {
        assert_eq!(*revocation, mock.revocation_url(), "{app}");
    }
    // The profile restates these two, and the mock enforces the profile's.
    if let Some(methods) = server.get("token_endpoint_auth_methods_supported") {
        assert_eq!(
            json!(profile.registration.token_endpoint_auth_methods),
            *methods,
            "{app}: registration.token_endpoint_auth_methods is not the recorded list"
        );
    }
    assert_eq!(
        served.get("code_challenge_methods_supported"),
        server.get("code_challenge_methods_supported"),
        "{app}: PKCE methods"
    );
    if profile.registration.kind == RegistrationKind::Dcr {
        assert!(served.get("registration_endpoint").is_some(), "{app}");
    }

    if profile.discovery.api_only {
        assert!(observed["mcp_url"].is_null(), "{app}");
        return;
    }
    // A tenant vendor's account is a subdomain; the mock's is a path.
    let tenant = if profile.discovery.tenant_addressed {
        "/mock-tenant"
    } else {
        ""
    };
    assert_eq!(
        without_origins(&mock.mcp_url()),
        format!(
            "{tenant}{}",
            without_origins(observed["mcp_url"].as_str().unwrap_or_default())
        ),
        "{app}: MCP path"
    );

    // What a client without a token gets, and where that sends it.
    let initialize = fetch(http.post(mock.mcp_url()).json(&rpc(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}}),
    )))
    .await;
    assert_eq!(
        Some(u64::from(initialize.status.as_u16())),
        observed["initialize_status"].as_u64(),
        "{app}: unauthenticated initialize"
    );
    let expected_challenge = match initialize.status.as_u16() {
        401 => ChallengeOn::Initialize,
        _ => ChallengeOn::ToolsCall,
    };
    assert_eq!(profile.discovery.challenge_on, expected_challenge, "{app}");
    let challenge = initialize
        .headers
        .get(header::WWW_AUTHENTICATE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let recorded_challenge = observed["www_authenticate"].as_str().unwrap_or_default();
    assert_eq!(
        without_origins(challenge),
        without_origins(recorded_challenge),
        "{app}: challenge"
    );

    let resource = &observed["protected_resource"];
    if resource.is_object() {
        let named = challenge
            .split_once("resource_metadata=\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(url, _)| url.to_owned());
        let url = named.unwrap_or_else(|| {
            format!(
                "{origin}/.well-known/oauth-protected-resource{tenant}{}",
                path_of(&observed["mcp_url"])
            )
        });
        assert!(url.starts_with(&origin), "{app}: {url}");
        let served = fetch(http.get(&url)).await;
        assert_eq!(served.status, StatusCode::OK, "{app}: {url}");
        let mut served = served.json();
        if !tenant.is_empty() {
            let resource = served["resource"].as_str().unwrap_or_default();
            served["resource"] = json!(resource.replacen(tenant, "", 1));
        }
        assert_eq!(
            json_without_origins(&served),
            json_without_origins(resource),
            "{app}: the mock's protected-resource metadata is not the recorded one"
        );
    }
}

each_app!(calibrated_discovery:
    autodesk,
    paypal,
    airtable, calendly, clickup, datadog, datadog_us5, dropbox, github, gmail,
    apify,
    apollo,
    attio,
    cloudflare,
    confluence,
    google_analytics, google_calendar, google_docs, google_drive,
    google_forms, google_meet, google_tasks, youtube,
    google_slides, google_classroom, google_chat, google_bigquery,
    google_search_console, google_sheets, granola, jira, linear, mercury, meta_ads,
    grafana,
    monday,
    netlify, notion, posthog, slack, stripe, todoist, trello,
    quo,
    sentry,
    supabase,
    typeform,
    webflow,
    klaviyo,
    pipedrive,
    vercel,
    exa,
    float,
    wispr_flow,
    highlevel,
    hubspot,
    coda,
    zendesk,
);

/// A token error's status, code, and style: RFC 6749's 4xx, Slack's
/// `ok: false`, or an error in a 200.
fn error_shape(status: u16, body: &Value) -> (u16, Value, &'static str) {
    let style = if body["ok"] == false {
        "ok_false"
    } else if status == 200 {
        "error_with_200"
    } else {
        "rfc6749"
    };
    // Compared as JSON, not as text: an object's keys may come in any order.
    (status, body["error"].clone(), style)
}

/// Calibration: the mock answers the request `token_error.json` records, a
/// refresh with an unknown client and token, as the vendor answered it.
async fn calibrated_token_error(app: &str) {
    let recorded = observation(app, "token_error.json");
    let mock = MockVendor::start(profile(app)).await;
    let answered = fetch(
        reqwest::Client::new()
            .post(mock.token_url())
            .header(header::ACCEPT, "application/json")
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", CALIBRATION_REFRESH_TOKEN),
                ("client_id", CALIBRATION_CLIENT_ID),
            ]),
    )
    .await;
    let recorded_status = u16::try_from(recorded["status"].as_u64().unwrap_or_default()).unwrap();
    assert_eq!(
        error_shape(answered.status.as_u16(), &answered.json()),
        error_shape(recorded_status, &recorded["body"]),
        "{app}: the mock's answer to {:?} is not the recorded one (status, error, style)",
        recorded["request"]
    );
    let media_type = |value: &str| {
        value
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    assert_eq!(
        media_type(
            answered
                .headers
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
        ),
        media_type(recorded["content_type"].as_str().unwrap_or_default()),
        "{app}: content type"
    );
}

each_app!(calibrated_token_error:
    autodesk,
    paypal,
    airtable,
    apify,
    apollo,
    attio,
    calendly,
    clickup,
    cloudflare,
    confluence,
    datadog,
    datadog_us5,
    dropbox,
    github,
    gmail,
    google_analytics,
    google_calendar,
    google_docs,
    google_slides,
    google_classroom,
    google_chat,
    google_bigquery,
    google_drive,
    google_forms,
    youtube,
    google_meet,
    google_tasks,
    google_search_console,
    google_sheets,
    grafana,
    granola,
    jira,
    linear,
    mercury,
    meta_ads,
    monday,
    netlify,
    notion,
    posthog,
    quo,
    sentry,
    slack,
    stripe,
    supabase,
    todoist,
    trello,
    typeform,
    webflow,
    klaviyo,
    pipedrive,
    vercel,
    exa,
    float,
    wispr_flow,
    highlevel,
    hubspot,
    coda,
    zendesk,
);
