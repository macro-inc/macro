use std::{collections::HashMap, sync::Arc};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::NaiveDate;
use connect_registry::{
    Access, ApiOAuth, ApiTokenRequest, App, AppId, ClientRegistration, OrgAllowlist, OrgSetup,
    Revocation, Status,
};
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use tower::ServiceExt as _;
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_string_contains, header as header_matcher, method, path, query_param},
};

use crate::router::{Components, router};
use connect_connections::{
    domain::{
        GrantCipher, Repository as _,
        oauth::{Client, LegacyHost, OAuthService},
    },
    outbound::{
        cipher::{EnvelopeCipher, LocalKeyWrapper},
        oauth::VendorOAuth,
    },
};
use connect_store::{PostgresRepository, test_support::TestDatabase};

#[test]
fn redirect_origins_accept_only_https_or_local_http_without_paths() {
    use connect_core::domain::models::validate_origin;
    for origin in [
        "https://customer.example",
        "https://customer.example:8443",
        "http://localhost:8080",
        "http://127.0.0.1:8080",
    ] {
        assert!(validate_origin(origin).is_ok(), "{origin}");
    }
    for origin in [
        "http://customer.example",
        "https://customer.example/path",
        "https://customer.example/",
        "https://customer.example?x=1",
        "https://user@customer.example",
        "ftp://customer.example",
    ] {
        assert!(validate_origin(origin).is_err(), "{origin}");
    }
}

pub(crate) async fn vendor_server(
    kind: ClientRegistration,
    access_expires_in: i64,
    refresh_error: bool,
    refresh_expected: u64,
) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/mcp"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    Mock::given(method("GET")).and(path("/.well-known/oauth-authorization-server/mcp"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issuer": server.uri(),
            "authorization_endpoint": format!("{}/authorize", server.uri()),
            "token_endpoint": format!("{}/token", server.uri()),
            "registration_endpoint": if kind == ClientRegistration::Dcr { Some(format!("{}/register", server.uri())) } else { None },
            "client_id_metadata_document_supported": kind == ClientRegistration::Cimd,
            "response_types_supported": ["code"],
            "code_challenge_methods_supported": ["S256"]
        }))).mount(&server).await;
    if kind == ClientRegistration::Dcr {
        Mock::given(method("POST"))
            .and(path("/register"))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({
                "client_id": "dynamic-client", "client_secret": "dynamic-secret",
                "redirect_uris": ["https://connect.example/v1/oauth/callback"]
            })))
            .expect(1)
            .mount(&server)
            .await;
    }
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(header_matcher("accept", "application/json"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "first-token", "refresh_token": "refresh-secret",
            "token_type": "Bearer", "expires_in": access_expires_in, "scope": "read"
        })))
        .mount(&server)
        .await;
    if refresh_error {
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(header_matcher("accept", "application/json"))
            .and(body_string_contains("grant_type=refresh_token"))
            .respond_with(
                ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_grant"})),
            )
            .expect(1)
            .mount(&server)
            .await;
    } else {
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(header_matcher("accept", "application/json"))
            .and(body_string_contains("grant_type=refresh_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "refreshed-token", "refresh_token": "next-refresh",
                "token_type": "Bearer", "expires_in": 3600, "scope": "read"
            })))
            .expect(refresh_expected)
            .mount(&server)
            .await;
    }
    server
}

pub(crate) fn fixture(
    pool: sqlx::PgPool,
    server: &MockServer,
    kind: ClientRegistration,
    public_url: &str,
) -> (axum::Router, Arc<PostgresRepository>, &'static [App]) {
    fixture_with_api(pool, server, kind, public_url, None)
}

pub(crate) fn fixture_with_api(
    pool: sqlx::PgPool,
    server: &MockServer,
    kind: ClientRegistration,
    public_url: &str,
    api: Option<ApiOAuth>,
) -> (axum::Router, Arc<PostgresRepository>, &'static [App]) {
    build_fixture(pool, server, kind, public_url, api, false)
}

fn build_fixture(
    pool: sqlx::PgPool,
    server: &MockServer,
    kind: ClientRegistration,
    public_url: &str,
    api: Option<ApiOAuth>,
    customer_app: bool,
) -> (axum::Router, Arc<PostgresRepository>, &'static [App]) {
    build_org_fixture(pool, server, kind, public_url, api, customer_app, None)
}

fn build_org_fixture(
    pool: sqlx::PgPool,
    server: &MockServer,
    kind: ClientRegistration,
    public_url: &str,
    api: Option<ApiOAuth>,
    customer_app: bool,
    org_setup: Option<OrgSetup>,
) -> (axum::Router, Arc<PostgresRepository>, &'static [App]) {
    let app = App {
        id: AppId::parse("testapp").unwrap(),
        name: "Test".into(),
        description: "Test MCP".into(),
        access: vec![Access::Mcp],
        connector: connect_registry::Connector::VendorMcp,
        mcp_url: format!("{}/mcp", server.uri()),
        client_registration: kind,
        customer_app,
        scopes: vec!["read".into()],
        authorize_params: std::collections::BTreeMap::from([
            ("access_type".into(), "offline".into()),
            ("prompt".into(), "consent".into()),
        ]),
        revocation_url: None,
        revocation: Revocation::Token,
        revokes: None,
        consent_revokes: None,
        api,
        api_key: None,
        org_setup,
        tenant: None,
        superseded_by: None,
        pipedream_app_slugs: vec![],
        status: Status::Live,
        probed: NaiveDate::from_ymd_opt(2026, 10, 30).unwrap(),
        icon_svg: None,
        refresh_token_expires_in: None,
    };
    let own_apps = HashMap::from([(
        "testapp".into(),
        Client {
            id: "own-client".into(),
            secret: Some("own-secret".to_owned().into()),
            kind: ClientRegistration::OwnApp,
        },
    )]);
    fixture_from(pool, vec![app], own_apps, public_url)
}

fn fixture_from(
    pool: sqlx::PgPool,
    apps: Vec<App>,
    own_apps: HashMap<String, Client>,
    public_url: &str,
) -> (axum::Router, Arc<PostgresRepository>, &'static [App]) {
    fixture_sharing(pool, apps, own_apps, public_url, None)
}

/// As `fixture_from`, for a deployment whose whole-grant vendor apps
/// `shared_with` also uses.
fn fixture_sharing(
    pool: sqlx::PgPool,
    apps: Vec<App>,
    own_apps: HashMap<String, Client>,
    public_url: &str,
    shared_with: Option<&str>,
) -> (axum::Router, Arc<PostgresRepository>, &'static [App]) {
    fixture_retiring(
        pool,
        apps,
        own_apps,
        HashMap::new(),
        public_url,
        shared_with,
    )
}

/// As `fixture_sharing`, with own apps' earlier clients.
fn fixture_retiring(
    pool: sqlx::PgPool,
    apps: Vec<App>,
    own_apps: HashMap<String, Client>,
    retired: HashMap<String, Vec<Client>>,
    public_url: &str,
    shared_with: Option<&str>,
) -> (axum::Router, Arc<PostgresRepository>, &'static [App]) {
    let apps: &'static [App] = Box::leak(apps.into_boxed_slice());
    let repository = Arc::new(PostgresRepository::new(pool));
    let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
    )));
    let oauth = Arc::new(
        OAuthService::new(
            repository.clone(),
            cipher.clone(),
            Arc::new(VendorOAuth::new().unwrap()),
            apps,
            Url::parse(public_url).unwrap(),
            own_apps,
        )
        .with_retired_own_apps(retired)
        .with_whole_grants_shared_with(shared_with.map(str::to_owned)),
    );
    (
        router(Components::new(apps, repository.clone(), oauth).unwrap()),
        repository,
        apps,
    )
}

#[tokio::test]
async fn root_host_is_preserved_in_oauth_urls() {
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://localhost/connect_test")
        .unwrap();
    let (app, _, _) = fixture(
        pool,
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
    );
    let response = app
        .oneshot(
            Request::builder()
                .uri("/v1/oauth/client-metadata.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(
        body["client_id"],
        "https://connect.example/v1/oauth/client-metadata.json"
    );
    assert_eq!(
        body["redirect_uris"][0],
        "https://connect.example/v1/oauth/callback"
    );
}

#[test]
fn a_customers_client_partition_is_a_hash_of_its_id() {
    use connect_connections::domain::oauth::{client_partition, is_client_partition, token_user};
    let customer = uuid::Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
    // sha256("connect-oauth-client:00000000-0000-4000-8000-000000000001")[..16]
    assert_eq!(
        client_partition(customer),
        "3b3d12d0b4a40c49fb335f911aacb54b"
    );
    assert!(is_client_partition(&client_partition(customer)));
    assert_ne!(
        client_partition(customer),
        client_partition(uuid::Uuid::nil())
    );
    for bad in [
        "",
        "3b3d12d0b4a40c49fb335f911aacb54",
        "3b3d12d0b4a40c49fb335f911aacb54b0",
        "3B3D12D0B4A40C49FB335F911AACB54B",
        "3b3d12d0b4a40c49fb335f911aacb54g",
        "../d12d0b4a40c49fb335f911aacb54b",
    ] {
        assert!(!is_client_partition(bad), "{bad}");
    }

    assert_eq!(token_user("user-1:grant-1:secret"), Some("user-1"));
    for token in ["opaque", "a:b", ":b:c", "a::c", "a:b:", "a:b:c:d"] {
        assert_eq!(token_user(token), None, "{token}");
    }
}

#[tokio::test]
async fn a_customers_metadata_document_is_named_by_its_own_url() {
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://localhost/connect_test")
        .unwrap();
    let (app, _, _) = fixture(
        pool,
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
    );
    let get = |uri: String| {
        let app = app.clone();
        async move {
            let response = app
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    let partition = "3b3d12d0b4a40c49fb335f911aacb54b";
    let path = format!("/v1/oauth/clients/{partition}/client-metadata.json");
    let (status, body) = get(path.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["client_id"], format!("https://connect.example{path}"));
    assert_eq!(
        body["redirect_uris"],
        json!(["https://connect.example/v1/oauth/callback"])
    );
    let (_, shared) = get("/v1/oauth/client-metadata.json".to_owned()).await;
    for field in [
        "client_name",
        "grant_types",
        "response_types",
        "token_endpoint_auth_method",
    ] {
        assert_eq!(body[field], shared[field], "{field}");
    }
    for bad in [
        "3B3D12D0B4A40C49FB335F911AACB54B",
        "3b3d12d0b4a40c49fb335f911aacb54",
        "3b3d12d0b4a40c49fb335f911aacb54bz",
        "not-a-partition",
    ] {
        let (status, _) = get(format!("/v1/oauth/clients/{bad}/client-metadata.json")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{bad}");
    }
}

pub(crate) async fn start(app: &axum::Router, key: &str, redirect_url: &str) -> (String, String) {
    let response = app.clone().oneshot(Request::builder().method(Method::POST).uri("/v1/connect-sessions")
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"external_user_id":"user-a","app_id":"testapp","redirect_url":redirect_url}).to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let connect_url = body["connect_url"].as_str().unwrap();
    let path = Url::parse(connect_url).unwrap().path().to_owned();
    let response = app
        .clone()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let authorization_url = response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned();
    let state = Url::parse(&authorization_url)
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == "state")
        .unwrap()
        .1
        .into_owned();
    (authorization_url, state)
}

pub(crate) async fn callback(app: &axum::Router, state: &str, extra: &str) -> String {
    let mut url = Url::parse("http://localhost/v1/oauth/callback").unwrap();
    url.query_pairs_mut()
        .append_pair("state", state)
        .append_pair("code", "ok");
    if !extra.is_empty() {
        url.query_pairs_mut().append_pair("error", extra);
    }
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("{}?{}", url.path(), url.query().unwrap()))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned()
}

async fn export(app: &axum::Router, key: &str) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/users/user-a/connections/testapp/token")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    (status, body)
}

/// user-a's testapp `access` as each listing reports it: the user's
/// connections, the customer's connections, and the users page. Every
/// listing must show testapp once and never a hidden `:api` row.
async fn listed_access(app: &axum::Router, key: &str) -> Vec<Value> {
    let mut found = Vec::new();
    for (uri, path) in [
        ("/v1/users/user-a/connections", ""),
        ("/v1/connections", "/items"),
        ("/v1/users", "/items/0/connections"),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header(header::AUTHORIZATION, format!("Bearer {key}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let body: Value =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        let connections = body.pointer(path).and_then(Value::as_array).unwrap();
        let apps: Vec<&str> = connections
            .iter()
            .map(|connection| connection["appId"].as_str().unwrap())
            .collect();
        assert_eq!(apps, ["testapp"], "{uri}");
        found.push(connections[0]["access"].clone());
    }
    found
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn cimd_flow_state_reuse_expiry_allowlist_and_vendor_error() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        pool.clone(),
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
    );
    let metadata = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/oauth/client-metadata.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(metadata.status(), StatusCode::OK);
    let metadata: Value =
        serde_json::from_slice(&metadata.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(
        metadata["client_id"],
        "https://connect.example/v1/oauth/client-metadata.json"
    );
    assert_eq!(
        metadata["redirect_uris"][0],
        "https://connect.example/v1/oauth/callback"
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let denied = app.clone().oneshot(Request::builder().method(Method::POST).uri("/v1/connect-sessions")
        .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"external_user_id":"user-a","app_id":"testapp","redirect_url":"https://wrong.example/done"}).to_string())).unwrap()).await.unwrap();
    assert_eq!(denied.status(), StatusCode::BAD_REQUEST);
    for redirect_url in [
        "https://customer.example/done?status=connected",
        "https://user@customer.example/done",
    ] {
        let response = app.clone().oneshot(Request::builder().method(Method::POST).uri("/v1/connect-sessions")
            .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"external_user_id":"user-a","app_id":"testapp","redirect_url":redirect_url}).to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    let (authorization_url, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        authorization_url.contains(
            "client_id=https%3A%2F%2Fconnect.example%2Fv1%2Foauth%2Fclient-metadata.json"
        )
    );
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    // Was a bug: a second callback for a completed connection reported reused_state.
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    // Was a bug: the connect URL remained usable after its callback completed.
    let session_token: String =
        sqlx::query_scalar("SELECT session_token FROM oauth_states WHERE state = $1")
            .bind(&state)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (status, page) = connect_page(&app, &format!("/v1/connect/{session_token}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(page.contains("This link expired"));
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["accessToken"], "first-token");
    Mock::given(method("GET"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"tools": []})))
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let resource = reqwest::Client::new()
        .get(format!("{}/mcp", vendor.uri()))
        .bearer_auth(body["accessToken"].as_str().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(resource.status(), reqwest::StatusCode::OK);
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    sqlx::query(
        "UPDATE oauth_states SET expires_at = now() - interval '1 second' WHERE state = $1",
    )
    .bind(&state)
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        callback(&app, &state, "")
            .await
            .contains("reason=expired_state")
    );
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "access_denied")
            .await
            .contains("reason=access_denied")
    );
    vendor.verify().await;
}

async fn post_session(app: &axum::Router, key: &str, body: Value) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/connect-sessions")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    (status, body)
}

#[tokio::test]
async fn a_session_without_redirect_url_lands_on_connects_own_page() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
    );
    // No allowed origins at all: Connect's own page needs none.
    let key = repository
        .create_customer_with_origins("No origins", &[])
        .await
        .unwrap();
    let (status, body) = post_session(
        &app,
        key.as_str(),
        json!({"external_user_id": "user-a", "app_id": "testapp"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let path = Url::parse(body["connect_url"].as_str().unwrap())
        .unwrap()
        .path()
        .to_owned();
    let response = app
        .clone()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let state = state_of(response.headers()[header::LOCATION].to_str().unwrap());
    assert_eq!(
        callback(&app, &state, "").await,
        "https://connect.example/connected?status=connected&app_id=testapp"
    );

    // A redirect_url the customer gives is still checked against its origins.
    let (status, body) = post_session(
        &app,
        key.as_str(),
        json!({"external_user_id": "user-a", "app_id": "testapp",
            "redirect_url": "https://customer.example/done"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "redirect_origin_not_allowed");
}

#[tokio::test]
async fn a_redirect_url_outside_the_allowed_origins_is_refused() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
    );
    let key = customer(&repository).await;
    let (status, body) = post_session(
        &app,
        key.as_str(),
        json!({"external_user_id": "user-a", "app_id": "testapp",
            "redirect_url": "https://wrong.example/done"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "redirect_origin_not_allowed");
    let (status, _) = post_session(
        &app,
        key.as_str(),
        json!({"external_user_id": "user-a", "app_id": "testapp"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn legacy_host_keeps_named_apps_on_its_callback_and_answers_its_own_metadata() {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://localhost/connect_test")
        .unwrap();
    let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
    )));
    let oauth = OAuthService::new(
        Arc::new(PostgresRepository::new(pool)),
        cipher,
        Arc::new(VendorOAuth::new().unwrap()),
        &[],
        Url::parse("https://new.example").unwrap(),
        HashMap::new(),
    )
    .with_legacy_host(Some(LegacyHost {
        url: Url::parse("https://old.example").unwrap(),
        callback_apps: vec!["slack".into()],
    }));
    assert_eq!(
        oauth.callback_url("slack"),
        "https://old.example/v1/oauth/callback"
    );
    assert_eq!(
        oauth.callback_url("linear"),
        "https://new.example/v1/oauth/callback"
    );
    for (host, expected) in [
        (Some("old.example"), "https://old.example"),
        (Some("new.example"), "https://new.example"),
        (Some("evil.example"), "https://new.example"),
        (None, "https://new.example"),
    ] {
        assert_eq!(
            oauth.client_metadata_url_for_host(host),
            format!("{expected}/v1/oauth/client-metadata.json")
        );
    }
}

#[tokio::test]
async fn dcr_grant_refreshes_with_its_own_secret_after_the_host_changes() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::Dcr, 30, false, 0).await;
    let (old_host, repository, _) = fixture(
        pool.clone(),
        &vendor,
        ClientRegistration::Dcr,
        "https://old.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&old_host, &key, "https://customer.example/done").await;
    assert!(
        callback(&old_host, &state, "")
            .await
            .contains("status=connected")
    );
    let (new_host, _, _) = fixture(
        pool,
        &vendor,
        ClientRegistration::Dcr,
        "https://new.example",
    );
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(header_matcher(
            "authorization",
            format!("Basic {}", STANDARD.encode("dynamic-client:dynamic-secret")).as_str(),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "refreshed-token", "refresh_token": "next-refresh",
            "token_type": "Bearer", "expires_in": 3600, "scope": "read"
        })))
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let (status, body) = export(&new_host, &key).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["accessToken"], "refreshed-token");
    vendor.verify().await;
}

#[tokio::test]
async fn dcr_registers_once_and_reconnects() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::Dcr, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        pool,
        &vendor,
        ClientRegistration::Dcr,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    for _ in 0..2 {
        let (authorization_url, state) = start(&app, &key, "https://customer.example/done").await;
        assert!(authorization_url.contains("client_id=dynamic-client"));
        assert!(
            callback(&app, &state, "")
                .await
                .contains("status=connected")
        );
    }
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK);
    Mock::given(method("GET"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"tools": []})))
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let resource = reqwest::Client::new()
        .get(format!("{}/mcp", vendor.uri()))
        .bearer_auth(body["accessToken"].as_str().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(resource.status(), reqwest::StatusCode::OK);
    vendor.verify().await;
}

#[tokio::test]
async fn dcr_registers_again_when_the_vendor_forgets_the_client() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::Dcr, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        pool,
        &vendor,
        ClientRegistration::Dcr,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (authorization_url, _) = start(&app, &key, "https://customer.example/done").await;
    assert!(authorization_url.contains("client_id=dynamic-client"));
    // The vendor drops the client, as Supabase does.
    Mock::given(method("GET"))
        .and(path("/authorize"))
        .and(query_param("client_id", "dynamic-client"))
        .respond_with(
            ResponseTemplate::new(422).set_body_json(json!({"message": "Unrecognized client_id"})),
        )
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(method("POST"))
        .and(path("/register"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "client_id": "fresh-client", "client_secret": "fresh-secret",
            "redirect_uris": ["https://connect.example/v1/oauth/callback"]
        })))
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    for _ in 0..2 {
        let (authorization_url, state) = start(&app, &key, "https://customer.example/done").await;
        assert!(authorization_url.contains("client_id=fresh-client"));
        assert!(
            callback(&app, &state, "")
                .await
                .contains("status=connected")
        );
    }
    vendor.verify().await;
}

// Superhuman (Coda) cuts a token's scopes down to those its DCR client was
// registered with: a client registered while the app asked for none gave
// tokens with no scope, and its MCP server answered them with a 500.
#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn dcr_registers_again_for_scopes_the_cached_client_lacks() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::Dcr, 3600, false, 0).await;
    sqlx::query("INSERT INTO oauth_clients (issuer, redirect_uri, client_id) VALUES ($1, $2, $3)")
        .bind(vendor.uri())
        .bind("https://connect.example/v1/oauth/callback")
        .bind("unscoped-client")
        .execute(&pool)
        .await
        .unwrap();
    let (app, repository, _) = fixture(
        pool,
        &vendor,
        ClientRegistration::Dcr,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    for _ in 0..2 {
        let (authorization_url, state) = start(&app, &key, "https://customer.example/done").await;
        assert!(authorization_url.contains("client_id=dynamic-client"));
        assert!(
            callback(&app, &state, "")
                .await
                .contains("status=connected")
        );
    }
    let registration = vendor
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.url.path() == "/register")
        .unwrap();
    let registration: serde_json::Value = serde_json::from_slice(&registration.body).unwrap();
    assert_eq!(registration["scope"], "read");
    vendor.verify().await;
}

/// A new connect session for user-a's testapp: its connect URL's path.
async fn new_connect_path(
    app: &axum::Router,
    key: &connect_core::domain::CustomerApiKey,
) -> String {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/connect-sessions")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"external_user_id":"user-a","app_id":"testapp","redirect_url":"https://customer.example/done"})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    Url::parse(body["connect_url"].as_str().unwrap())
        .unwrap()
        .path()
        .to_owned()
}

async fn connect_page(app: &axum::Router, path: &str) -> (StatusCode, String) {
    let response = app
        .clone()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

/// Posts a connect form. A form that goes on to the vendor is answered with a
/// page that navigates there (`site::onward`); that answer comes back as the
/// 303 a browser effectively follows, so tests read its `Location`.
async fn post_customer_app(app: &axum::Router, path: &str, form: &str) -> axum::response::Response {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(path)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    let onward = (parts.status == StatusCode::OK)
        .then(|| connect_site::test_support::onward_url(&String::from_utf8_lossy(&bytes)))
        .flatten();
    match onward {
        Some(url) => {
            assert!(!parts.headers.contains_key(header::LOCATION));
            axum::response::Response::builder()
                .status(StatusCode::SEE_OTHER)
                .header(header::LOCATION, url)
                .body(Body::empty())
                .unwrap()
        }
        None => axum::response::Response::from_parts(parts, Body::from(bytes)),
    }
}

#[tokio::test]
async fn required_org_setup_is_shown_before_the_vendor_once_per_connect() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    let (app, repository, _) = build_org_fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
        None,
        false,
        Some(OrgSetup {
            summary: "An admin allows Connect.".into(),
            steps: vec!["Open Settings > MCP.".into()],
            settings_url: "https://vendor.example/settings?a=1&b=2".into(),
            required: true,
            allowlist: Some(OrgAllowlist::Callback),
        }),
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let response = app.clone().oneshot(Request::builder().method(Method::POST).uri("/v1/connect-sessions")
        .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"external_user_id":"user-a","app_id":"testapp","redirect_url":"https://customer.example/done"}).to_string())).unwrap()).await.unwrap();
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let path = Url::parse(body["connect_url"].as_str().unwrap())
        .unwrap()
        .path()
        .to_owned();

    let (status, page) = connect_page(&app, &path).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("An admin allows Connect."));
    assert!(page.contains("Open Settings &gt; MCP."));
    assert!(page.contains("https://connect.example/v1/oauth/callback"));
    assert!(page.contains("settings?a=1&amp;b=2"));
    assert!(page.contains(r#"href="?proceed=1""#));

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("{path}?proceed=1"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn customer_app_is_set_up_at_connect_time_and_signs_the_exchange() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, repository, _) = build_fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
        None,
        true,
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let response = app.clone().oneshot(Request::builder().method(Method::POST).uri("/v1/connect-sessions")
        .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"external_user_id":"user-a","app_id":"testapp","redirect_url":"https://customer.example/done"}).to_string())).unwrap()).await.unwrap();
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let path = Url::parse(body["connect_url"].as_str().unwrap())
        .unwrap()
        .path()
        .to_owned();

    // No app yet: the setup page, with a manifest carrying the scopes and callback.
    let (status, page) = connect_page(&app, &path).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("manifest_json"));
    assert!(page.contains("connect.example%2Fv1%2Foauth%2Fcallback"));
    assert!(page.contains("is_mcp_enabled"));

    // Blank or malformed: back to the page. Nothing to fall back on yet.
    let response = post_customer_app(&app, &path, "client_id=&client_secret=").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = post_customer_app(&app, &path, "client_id=abc&client_secret=short").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = post_customer_app(
        &app,
        &path,
        "client_id=123.456&client_secret=customersecret000",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let authorization_url = response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(authorization_url.contains("client_id=123.456"));
    let state = Url::parse(&authorization_url)
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == "state")
        .unwrap()
        .1
        .into_owned();
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    let basic = format!("Basic {}", STANDARD.encode("123.456:customersecret000"));
    let requests = vendor.received_requests().await.unwrap();
    assert!(requests.iter().any(|request| {
        String::from_utf8_lossy(&request.body).contains("client_secret=customersecret000")
            || request
                .headers
                .get(header::AUTHORIZATION)
                .is_some_and(|value| value.as_bytes() == basic.as_bytes())
    }));

    // The used link is spent. A reconnect, on a new one, shows the stored app
    // and can keep it, without repeating the secret.
    assert_eq!(connect_page(&app, &path).await.0, StatusCode::BAD_REQUEST);
    let path = new_connect_path(&app, &key).await;
    let (status, page) = connect_page(&app, &path).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("123.456"));
    assert!(!page.contains("customersecret000"));
    let response = post_customer_app(&app, &path, "client_id=&client_secret=&use_stored=").await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(
        response.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .contains("client_id=123.456")
    );
}

#[tokio::test]
async fn expired_connect_link_gets_a_page_not_json() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, _, _) = build_fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
        None,
        true,
    );
    let (status, page) = connect_page(&app, "/v1/connect/expired").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(page.contains("This link expired"));

    let response = post_customer_app(
        &app,
        "/v1/connect/expired",
        "client_id=123.456&client_secret=customersecret000",
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let page = String::from_utf8(body.to_vec()).unwrap();
    assert!(page.contains("This link expired"));
    assert!(!page.contains("customersecret000"));
}

// Was a bug: a vendor that drops `state` when the user declines, or an old
// callback URL after its state was purged, showed the user axum's plain-text
// extractor error or the API's JSON.
#[tokio::test]
async fn callback_without_a_usable_state_gets_a_page_not_json() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, _, _) = build_fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
        None,
        true,
    );
    for path in [
        "/v1/oauth/callback?error=access_denied",
        "/v1/oauth/callback?code=",
        "/v1/oauth/callback?state=purged&code=x",
    ] {
        let (status, page) = connect_page(&app, path).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
        assert!(page.contains("This link expired"), "{path}: {page}");
    }
}

#[tokio::test]
async fn callback_from_a_vendor_side_install_gets_the_installed_page() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, _, _) = build_fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
        None,
        true,
    );
    let (status, page) = connect_page(&app, "/v1/oauth/callback?code=installcode123").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Macro Connect is installed"), "{page}");
    assert!(!page.contains("installcode123"), "{page}");
    assert!(!page.contains("Slack"), "{page}");
    let requests = vendor.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|request| request.url.path() != "/token"),
        "{requests:?}"
    );
}

#[tokio::test]
async fn own_app_refreshes_concurrent_exports_once() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 1).await;
    let (app, repository, _) = fixture(
        pool,
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (authorization_url, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(authorization_url.contains("client_id=own-client"));
    let query: HashMap<_, _> = Url::parse(&authorization_url)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect();
    assert_eq!(query["access_type"], "offline");
    assert_eq!(query["prompt"], "consent");
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    let (first, second) = tokio::join!(export(&app, &key), export(&app, &key));
    assert_eq!(first.0, StatusCode::OK);
    assert_eq!(second.0, StatusCode::OK);
    assert_eq!(first.1["accessToken"], "refreshed-token");
    assert_eq!(second.1["accessToken"], "refreshed-token");
    Mock::given(method("GET"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer refreshed-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"tools": []})))
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let resource = reqwest::Client::new()
        .get(format!("{}/mcp", vendor.uri()))
        .bearer_auth(first.1["accessToken"].as_str().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(resource.status(), reqwest::StatusCode::OK);
    vendor.verify().await;
}

#[derive(Clone, Default)]
struct RefreshEvents(Arc<std::sync::Mutex<Vec<RefreshEvent>>>);

#[derive(Debug)]
struct RefreshEvent {
    message: String,
    app_id: Option<String>,
    reason: Option<String>,
    level: tracing::Level,
}

#[derive(Default)]
struct RefreshFields {
    message: Option<String>,
    app_id: Option<String>,
    reason: Option<String>,
}

impl tracing::field::Visit for RefreshFields {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        match field.name() {
            "message" => self.message = Some(value.to_owned()),
            "app_id" => self.app_id = Some(value.to_owned()),
            "reason" => self.reason = Some(value.to_owned()),
            _ => {}
        }
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.record_str(field, &format!("{value:?}"));
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for RefreshEvents {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut fields = RefreshFields::default();
        event.record(&mut fields);
        if let Some(
            message @ ("grant refresh ok" | "grant refresh failed" | "grant refresh unavailable"),
        ) = fields.message.as_deref()
        {
            self.0.lock().unwrap().push(RefreshEvent {
                message: message.to_owned(),
                app_id: fields.app_id,
                reason: fields.reason,
                level: *event.metadata().level(),
            });
        }
    }
}

/// Every value recorded for `attempts` and `outcome` on a
/// `connect.token.refresh` span. tracing's log output prints each record, so
/// there must be exactly one of each.
#[derive(Clone, Default)]
struct RefreshOutcomes(Arc<std::sync::Mutex<(Vec<tracing::span::Id>, Vec<String>)>>);

struct OutcomeField<'a>(&'a mut Vec<String>);

impl tracing::field::Visit for OutcomeField<'_> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if matches!(field.name(), "attempts" | "outcome") {
            self.0.push(format!("{}={value}", field.name()));
        }
    }

    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        self.record_str(field, &value.to_string());
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.record_str(field, &format!("{value:?}"));
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for RefreshOutcomes {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        id: &tracing::span::Id,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        if attrs.metadata().name() == "connect.token.refresh" {
            let mut seen = self.0.lock().unwrap();
            seen.0.push(id.clone());
            attrs.record(&mut OutcomeField(&mut seen.1));
        }
    }

    fn on_record(
        &self,
        id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut seen = self.0.lock().unwrap();
        if seen.0.contains(id) {
            values.record(&mut OutcomeField(&mut seen.1));
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn refresh_logs_one_outcome_for_success_refusal_and_vendor_failure() {
    use tracing_subscriber::prelude::*;

    // A 503 is tried four times; a refusal once.
    for (vendor_status, expected_status, expected_message, expected_reason, fields) in [
        (
            200,
            StatusCode::OK,
            "grant refresh ok",
            None,
            ["attempts=1", "outcome=refreshed"],
        ),
        (
            400,
            StatusCode::CONFLICT,
            "grant refresh failed",
            Some("invalid_grant"),
            ["attempts=1", "outcome=invalid_grant"],
        ),
        (
            503,
            StatusCode::BAD_GATEWAY,
            "grant refresh unavailable",
            None,
            ["attempts=4", "outcome=unavailable"],
        ),
    ] {
        let database = TestDatabase::new().await;
        let vendor = vendor_server(
            ClientRegistration::OwnApp,
            30,
            vendor_status == 400,
            u64::from(vendor_status == 200),
        )
        .await;
        if vendor_status == 503 {
            Mock::given(method("POST"))
                .and(path("/token"))
                .and(body_string_contains("grant_type=refresh_token"))
                .respond_with(ResponseTemplate::new(503))
                .with_priority(1)
                .expect(4)
                .mount(&vendor)
                .await;
        }
        let (app, repository, _) = fixture(
            database.pool().clone(),
            &vendor,
            ClientRegistration::OwnApp,
            "https://connect.example",
        );
        let key = repository
            .create_customer_with_origins("Macro", &["https://customer.example".into()])
            .await
            .unwrap();
        let (_, state) = start(&app, &key, "https://customer.example/done").await;
        assert!(
            callback(&app, &state, "")
                .await
                .contains("status=connected")
        );

        let events = RefreshEvents::default();
        let outcomes = RefreshOutcomes::default();
        let subscriber = tracing_subscriber::registry()
            .with(events.clone())
            .with(outcomes.clone());
        let (status, body) = {
            let _guard = tracing::subscriber::set_default(subscriber);
            export(&app, &key).await
        };
        assert_eq!(status, expected_status, "{body}");
        {
            let events = events.0.lock().unwrap();
            assert_eq!(events.len(), 1, "{events:?}");
            assert_eq!(events[0].message, expected_message);
            assert_eq!(events[0].app_id.as_deref(), Some("testapp"));
            assert_eq!(events[0].reason.as_deref(), expected_reason);
            assert_eq!(events[0].level, tracing::Level::INFO);
        }
        assert_eq!(outcomes.0.lock().unwrap().1, fields);
        vendor.verify().await;
    }
}

/// The connect flow spans seen so far, and every `outcome` recorded on them.
type FlowRecords = (Vec<(tracing::span::Id, &'static str)>, Vec<String>);

/// Every `outcome` recorded on a connect flow's spans, as "<span> <value>".
/// tracing's log output prints each record, so each span must have one.
#[derive(Clone, Default)]
struct FlowOutcomes(Arc<std::sync::Mutex<FlowRecords>>);

impl FlowOutcomes {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().1)
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for FlowOutcomes {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        id: &tracing::span::Id,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let name = attrs.metadata().name();
        if matches!(
            name,
            "connect.session.create" | "connect.authorize" | "connect.callback"
        ) {
            let mut seen = self.0.lock().unwrap();
            seen.0.push((id.clone(), name));
            let mut fields = Vec::new();
            attrs.record(&mut OutcomeField(&mut fields));
            seen.1
                .extend(fields.into_iter().map(|field| format!("{name} {field}")));
        }
    }

    fn on_record(
        &self,
        id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut seen = self.0.lock().unwrap();
        let Some(name) = seen
            .0
            .iter()
            .find(|(seen, _)| seen == id)
            .map(|(_, name)| *name)
        else {
            return;
        };
        let mut fields = Vec::new();
        values.record(&mut OutcomeField(&mut fields));
        seen.1
            .extend(fields.into_iter().map(|field| format!("{name} {field}")));
    }
}

// Was a bug: session create, authorize and callback pre-filled
// outcome="error", so every log line printed it beside the real outcome.
#[tokio::test(flavor = "current_thread")]
async fn connect_flow_spans_log_one_outcome_each() {
    use tracing_subscriber::prelude::*;

    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
    );
    let key = customer(&repository).await;
    let outcomes = FlowOutcomes::default();
    let _guard =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(outcomes.clone()));

    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert_eq!(
        outcomes.take(),
        [
            "connect.session.create outcome=created",
            "connect.authorize outcome=redirected"
        ]
    );
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    assert_eq!(outcomes.take(), ["connect.callback outcome=connected"]);
    // A second callback for the finished connection still lands connected.
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    assert_eq!(outcomes.take(), ["connect.callback outcome=connected"]);

    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    outcomes.take();
    assert!(
        callback(&app, &state, "access_denied")
            .await
            .contains("status=error")
    );
    assert_eq!(outcomes.take(), ["connect.callback outcome=error"]);

    let (status, _) = post_session(
        &app,
        key.as_str(),
        json!({"external_user_id": "user-a", "app_id": "testapp",
            "redirect_url": "https://wrong.example/done"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        outcomes.take(),
        ["connect.session.create outcome=redirect_denied"]
    );

    // The vendor's metadata is gone, so authorize fails after finding the session.
    let (status, body) = post_session(
        &app,
        key.as_str(),
        json!({"external_user_id": "user-a", "app_id": "testapp",
            "redirect_url": "https://customer.example/done"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    outcomes.take();
    vendor.reset().await;
    let connect_url = Url::parse(body["connect_url"].as_str().unwrap()).unwrap();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(connect_url.path())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        response.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .contains("status=error")
    );
    assert_eq!(outcomes.take(), ["connect.authorize outcome=error"]);
}

/// Every field recorded on a `connect.*` span, as (span, field, value).
#[derive(Clone, Default)]
struct ConnectSpanFields(Arc<std::sync::Mutex<ConnectSpanRecords>>);

type ConnectSpanRecords = (
    Vec<(tracing::span::Id, &'static str)>,
    Vec<(&'static str, &'static str, String)>,
);

struct AllFields<'a>(
    &'static str,
    &'a mut Vec<(&'static str, &'static str, String)>,
);

impl tracing::field::Visit for AllFields<'_> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.1.push((self.0, field.name(), value.to_owned()));
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.1.push((self.0, field.name(), format!("{value:?}")));
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for ConnectSpanFields {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        id: &tracing::span::Id,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let name = attrs.metadata().name();
        if name.starts_with("connect.") {
            let mut seen = self.0.lock().unwrap();
            seen.0.push((id.clone(), name));
            attrs.record(&mut AllFields(name, &mut seen.1));
        }
    }

    fn on_record(
        &self,
        id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut seen = self.0.lock().unwrap();
        let Some(name) = seen
            .0
            .iter()
            .find(|(seen, _)| seen == id)
            .map(|(_, name)| *name)
        else {
            return;
        };
        values.record(&mut AllFields(name, &mut seen.1));
    }
}

#[tokio::test(flavor = "current_thread")]
async fn connect_attempt_joins_a_connect_flows_spans_without_the_token() {
    use tracing_subscriber::prelude::*;

    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
    );
    let key = customer(&repository).await;
    let fields = ConnectSpanFields::default();
    let guard =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(fields.clone()));

    let (status, body) = post_session(
        &app,
        key.as_str(),
        json!({"external_user_id": "user-a", "app_id": "testapp",
            "redirect_url": "https://customer.example/done"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let connect_url = Url::parse(body["connect_url"].as_str().unwrap()).unwrap();
    let token = connect_url.path().rsplit('/').next().unwrap().to_owned();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(connect_url.path())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let state = Url::parse(response.headers()[header::LOCATION].to_str().unwrap())
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == "state")
        .unwrap()
        .1
        .into_owned();
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    drop(guard);
    let (status, exported) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{exported}");
    let access_token = exported["accessToken"].as_str().unwrap();

    let records = fields.0.lock().unwrap().1.clone();
    let attempt = connect_connections::domain::funnel::attempt_id(&token);
    for span in [
        "connect.session.create",
        "connect.authorize",
        "connect.callback",
    ] {
        let attempts: Vec<_> = records
            .iter()
            .filter(|(name, field, _)| *name == span && *field == "connect_attempt")
            .map(|(_, _, value)| value.as_str())
            .collect();
        assert_eq!(attempts, [attempt.as_str()], "{span}: {records:?}");
    }
    assert!(
        records
            .iter()
            .any(|(name, field, _)| *name == "connect.callback" && *field == "connection_id"),
        "{records:?}"
    );
    for secret in [token.as_str(), state.as_str(), "user-a", access_token] {
        assert!(
            records.iter().all(|(_, _, value)| !value.contains(secret)),
            "{secret} in {records:?}"
        );
    }
}

/// A connected OwnApp grant 30 s from expiry, so the next export refreshes.
async fn connected_for_refresh(
    database: &TestDatabase,
    vendor: &MockServer,
) -> (axum::Router, String) {
    let (app, repository, _) = fixture(
        database.pool().clone(),
        vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    (app, key.as_str().to_owned())
}

// A vendor blip at the token endpoint used to fail the export: one 502, then
// a refresh that worked a minute later.
#[tokio::test]
async fn refresh_tries_again_after_a_vendor_5xx() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 1).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(502).set_body_string("<html>bad gateway</html>"))
        .up_to_n_times(2)
        .with_priority(1)
        .expect(2)
        .mount(&vendor)
        .await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    vendor.verify().await;
}

#[tokio::test]
async fn refresh_tries_again_after_the_vendor_drops_the_connection() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    // From here the token endpoint is a socket that hangs up on the first
    // request and answers the second.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let token_endpoint = format!("http://{}/token", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        drop(listener.accept().await.unwrap());
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut buffer = [0; 4096];
        while !String::from_utf8_lossy(&request).contains("grant_type=refresh_token") {
            let read = socket.read(&mut buffer).await.unwrap();
            assert_ne!(read, 0, "request ended early");
            request.extend_from_slice(&buffer[..read]);
        }
        let body = json!({
            "access_token": "refreshed-token", "refresh_token": "next-refresh",
            "token_type": "Bearer", "expires_in": 3600, "scope": "read"
        })
        .to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.shutdown().await.unwrap();
    });
    Mock::given(method("GET"))
        .and(path("/.well-known/oauth-authorization-server/mcp"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issuer": vendor.uri(),
            "authorization_endpoint": format!("{}/authorize", vendor.uri()),
            "token_endpoint": token_endpoint,
            "response_types_supported": ["code"],
            "code_challenge_methods_supported": ["S256"]
        })))
        .with_priority(1)
        .mount(&vendor)
        .await;

    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    server.await.unwrap();
}

// A refusal that isn't a dead grant is still a refusal: the vendor answered,
// and asking again gets the same answer.
#[tokio::test]
async fn refresh_never_tries_a_client_error_again() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({"error": "invalid_client"})))
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    vendor.verify().await;
}

/// Every `vendor_retry_after` recorded on any span.
#[derive(Clone, Default)]
struct RetryAfters(Arc<std::sync::Mutex<Vec<String>>>);

struct RetryAfterField<'a>(&'a mut Vec<String>);

impl tracing::field::Visit for RetryAfterField<'_> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "vendor_retry_after" {
            self.0.push(value.to_owned());
        }
    }

    fn record_debug(&mut self, _field: &tracing::field::Field, _value: &dyn std::fmt::Debug) {}
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for RetryAfters {
    fn on_record(
        &self,
        _id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        values.record(&mut RetryAfterField(&mut self.0.lock().unwrap()));
    }
}

// Exa answers a refresh with a 429 now and then: the vendor failing, not
// refusing. Asked to wait longer than Connect waits for anyone, it fails at
// once as "try again" rather than send requests the vendor said it would
// refuse, and the Retry-After lands in the log.
#[tokio::test(flavor = "current_thread")]
async fn refresh_logs_a_long_retry_after_and_does_not_hammer_the_vendor() {
    use tracing_subscriber::prelude::*;

    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "30")
                .set_body_json(json!({"message": "Too many requests"})),
        )
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let seen = RetryAfters::default();
    let subscriber = tracing_subscriber::registry().with(seen.clone());
    let (status, body) = {
        let _guard = tracing::subscriber::set_default(subscriber);
        export(&app, &key).await
    };
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert_eq!(*seen.0.lock().unwrap(), ["30"]);
    vendor.verify().await;
}

/// Matches every request until `wait` has passed since the first one: a
/// vendor that rate limits for as long as its Retry-After says.
struct UntilWaited {
    first: std::sync::Mutex<Option<std::time::Instant>>,
    wait: std::time::Duration,
}

impl wiremock::Match for UntilWaited {
    fn matches(&self, _request: &wiremock::Request) -> bool {
        let first = *self
            .first
            .lock()
            .unwrap()
            .get_or_insert_with(std::time::Instant::now);
        first.elapsed() < self.wait
    }
}

// Dev, 2026-11-23 10:43Z: Exa answered a refresh with 429 and Retry-After: 5;
// Connect tried again at 250ms and 1s, got two more 429s, and failed the
// export. Waiting as asked, the next try is answered.
#[tokio::test]
async fn refresh_waits_out_a_vendor_retry_after() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 1).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(UntilWaited {
            first: std::sync::Mutex::new(None),
            wait: std::time::Duration::from_secs(1),
        })
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "1")
                .set_body_json(json!({"message": "Too many requests"})),
        )
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    vendor.verify().await;
}

/// A refresh answer the vendor sends once it's back.
async fn vendor_back(vendor: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=refresh-secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "refreshed-token", "refresh_token": "refresh-secret",
            "token_type": "Bearer", "expires_in": 3600, "scope": "read"
        })))
        .with_priority(2)
        .expect(1)
        .mount(vendor)
        .await;
}

// Dev, 2026-12-01 10:43Z, which reset M3's clock: Exa answered a refresh at
// 10:43:10Z and again at 10:43:16Z, after its own Retry-After: 5, with 429s,
// and the export answered "unavailable". The next refresh, a minute later,
// worked. A request's refresh now has a try left after the second wait.
#[tokio::test]
async fn refresh_outlasts_two_rate_limits_with_retry_after_5() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "5")
                .set_body_json(json!({"message": "Too many requests"})),
        )
        .up_to_n_times(2)
        .with_priority(1)
        .expect(2)
        .mount(&vendor)
        .await;
    vendor_back(&vendor).await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let started = std::time::Instant::now();
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    let waited = started.elapsed();
    assert!(
        waited >= std::time::Duration::from_secs(10),
        "tried before Exa's Retry-After: {waited:?}"
    );
    assert!(
        waited < connect_connections::domain::oauth::REFRESH_DEADLINE,
        "{waited:?}"
    );
    vendor.verify().await;
}

// Dev, 2026-11-25 10:43Z: Google's token endpoint took about ten seconds to
// answer a refresh with a 500, too late in the shared ten-second window for
// a second try. A request's refresh now tries again.
#[tokio::test]
async fn refresh_tries_again_after_a_slow_vendor_500() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(
            ResponseTemplate::new(500)
                .set_delay(std::time::Duration::from_secs(10))
                .set_body_json(json!({"error": "internal_failure"})),
        )
        .up_to_n_times(1)
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    vendor_back(&vendor).await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    vendor.verify().await;
}

// A 503 for every try the shared patience has (three), then an answer.
#[tokio::test]
async fn refresh_outlasts_three_vendor_503s() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(3)
        .with_priority(1)
        .expect(3)
        .mount(&vendor)
        .await;
    vendor_back(&vendor).await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    vendor.verify().await;
}

// A vendor still rate limiting past the deadline: the request gets
// "unavailable" inside it, the grant stands and is due again a minute on,
// and the vendor got no try it said it would refuse.
#[tokio::test]
async fn refresh_gives_up_by_its_deadline_and_keeps_the_grant() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 1).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "5")
                .set_body_json(json!({"message": "Too many requests"})),
        )
        .up_to_n_times(4)
        .with_priority(1)
        .expect(4)
        .mount(&vendor)
        .await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let started = std::time::Instant::now();
    let (status, body) = export(&app, &key).await;
    let waited = started.elapsed();
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert!(
        waited < connect_connections::domain::oauth::REFRESH_DEADLINE,
        "{waited:?}"
    );
    let due = refresh_by_seconds(database.pool()).await.unwrap();
    assert!((50..=60).contains(&due), "refresh_by {due}s out");
    // The vendor is back: the same grant refreshes.
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    vendor.verify().await;
}

// A token endpoint that never answers is cut off at the deadline, not after
// its own 30 s timeout and a second try: Macro's clients wait 30 s in all.
#[tokio::test]
async fn a_hung_token_endpoint_is_cut_off_at_the_deadline() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(60)))
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let started = std::time::Instant::now();
    let (status, body) = export(&app, &key).await;
    let waited = started.elapsed();
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert!(
        waited
            >= connect_connections::domain::oauth::REFRESH_DEADLINE
                - std::time::Duration::from_secs(1)
            && waited
                < connect_connections::domain::oauth::REFRESH_DEADLINE
                    + std::time::Duration::from_secs(2),
        "{waited:?}"
    );
    let due = refresh_by_seconds(database.pool()).await.unwrap();
    assert!((50..=60).contains(&due), "refresh_by {due}s out");
    vendor.verify().await;
}

/// The recorded vendor failures, as facts to the pure decision: the
/// request's patience tries again in each, and the sweep's doesn't.
#[test]
fn a_requests_refresh_has_a_try_left_where_the_sweep_has_none() {
    use std::time::Duration;

    use connect_connections::domain::oauth::REFRESH_PATIENCE;
    use connect_core::domain::vendor::{Next, PATIENCE, Retry, next_try};

    // Exa, 2026-12-01: 429 + Retry-After: 5 at 0 s, again at ~6 s.
    let exa = (
        2,
        Duration::from_millis(6_100),
        Retry::After(Duration::from_secs(5)),
    );
    // Google, 2026-11-25: a 500 ten seconds after the first try started.
    let google = (1, Duration::from_secs(10), Retry::Backoff);
    // A fast 503 for every one of the shared patience's tries.
    let unavailable = (3, Duration::from_millis(1_300), Retry::Backoff);
    for (tries, elapsed, retry) in [exa, google, unavailable] {
        assert!(
            matches!(
                next_try(&REFRESH_PATIENCE, tries, elapsed, retry),
                Next::After(_)
            ),
            "{tries} {elapsed:?} {retry:?}"
        );
        assert_eq!(next_try(&PATIENCE, tries, elapsed, retry), Next::Stop);
    }
    assert_eq!(
        next_try(&REFRESH_PATIENCE, 2, Duration::from_millis(6_100), exa.2),
        Next::After(Duration::from_secs(5))
    );
    // Never past the deadline: a wait that ends too late, a try cut off at
    // it, a fourth failure, or a refusal ends the refresh.
    for (tries, elapsed, retry) in [
        (
            1,
            Duration::from_millis(100),
            Retry::After(Duration::from_secs(30)),
        ),
        (
            3,
            Duration::from_millis(12_200),
            Retry::After(Duration::from_secs(6)),
        ),
        (
            1,
            connect_connections::domain::oauth::REFRESH_DEADLINE,
            Retry::Backoff,
        ),
        (4, Duration::from_secs(3), Retry::Backoff),
        (1, Duration::ZERO, Retry::Never),
    ] {
        assert_eq!(
            next_try(&REFRESH_PATIENCE, tries, elapsed, retry),
            Next::Stop,
            "{tries} {elapsed:?} {retry:?}"
        );
    }
}

#[tokio::test]
async fn refresh_tries_again_after_a_rate_limit() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 1).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(429).set_body_json(json!({"error": "rate_limited"})))
        .up_to_n_times(1)
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    vendor.verify().await;
}

#[tokio::test]
async fn api_refresh_tries_again_after_a_vendor_5xx_or_rate_limit() {
    for vendor_status in [503, 429] {
        api_refresh_tries_again_after(vendor_status).await;
    }
}

async fn api_refresh_tries_again_after(vendor_status: u16) {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    mount_api_token(&vendor, "short-lived", 30, 2).await;
    let (app, repository, _) = fixture_with_api(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
        Some(api_oauth(&vendor, true)),
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    Mock::given(method("POST"))
        .and(path("/api/token"))
        .respond_with(ResponseTemplate::new(vendor_status))
        .up_to_n_times(1)
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{vendor_status}: {body}");
    assert_eq!(body["accessToken"], "short-lived");
    vendor.verify().await;
}

// Was a bug: three grant locks exhausted a three-connection pool before their DCR client reads.
#[tokio::test]
async fn dcr_refreshes_more_grants_than_pool_connections() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Dcr, 30, false, 4).await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::Dcr,
        "https://connect.example",
    );
    let mut keys = Vec::new();
    for _ in 0..4 {
        let key = repository
            .create_customer_with_origins("Macro", &["https://customer.example".into()])
            .await
            .unwrap();
        let (_, state) = start(&app, &key, "https://customer.example/done").await;
        assert!(
            callback(&app, &state, "")
                .await
                .contains("status=connected")
        );
        keys.push(key);
    }
    let exports = futures::future::join_all(keys.iter().map(|key| export(&app, key.as_str())));
    let results = tokio::time::timeout(std::time::Duration::from_secs(8), exports)
        .await
        .unwrap();
    for (status, body) in results {
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["accessToken"], "refreshed-token");
    }
    vendor.verify().await;
}

// Was a bug: dropping an export after the vendor rotated its refresh token rolled back the save.
#[tokio::test]
async fn abandoned_export_finishes_refresh_and_keeps_rotated_token() {
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    let (seen_tx, seen_rx) = tokio::sync::oneshot::channel();
    let seen = Arc::new(Mutex::new(Some(seen_tx)));
    let requests = Arc::new(AtomicUsize::new(0));
    Mock::given(method("POST")).and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(move |_: &wiremock::Request| {
            if requests.fetch_add(1, Ordering::SeqCst) == 0 {
                if let Some(sender) = seen.lock().unwrap().take() { let _ = sender.send(()); }
                ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(1))
                    .set_body_json(json!({"access_token":"refreshed-token","refresh_token":"next-refresh","token_type":"Bearer","expires_in":3600,"scope":"read"}))
            } else {
                ResponseTemplate::new(400).set_body_json(json!({"error":"invalid_grant"}))
            }
        }).with_priority(1).expect(1).mount(&vendor).await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    let request = tokio::spawn({
        let app = app.clone();
        let key = key.as_str().to_owned();
        async move { export(&app, &key).await }
    });
    seen_rx.await.unwrap();
    request.abort();
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    vendor.verify().await;
}

// Was a bug: a double click on the vendor's Allow, or the back button onto the
// callback, sent the same state twice, and the second told the customer the
// connect failed although the first had connected.
#[tokio::test]
async fn repeated_callback_after_a_connect_reports_connected() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
}

// Was a bug: a second vendor 401 after refresh marked a valid grant needs_reauth.
#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "test reads its isolated database"
)]
async fn repeated_vendor_unauthorized_after_refresh_keeps_connection_active() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 1).await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .respond_with(ResponseTemplate::new(401))
        .expect(2)
        .mount(&vendor)
        .await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/user-a/mcp/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let status: String =
        sqlx::query_scalar("SELECT status FROM connections WHERE external_user_id = 'user-a'")
            .fetch_one(database.pool())
            .await
            .unwrap();
    assert_eq!(status, "active");
    vendor.verify().await;
}

pub(crate) fn api_oauth(vendor: &MockServer, serves_mcp: bool) -> ApiOAuth {
    ApiOAuth {
        authorization_url: format!("{}/api/authorize", vendor.uri()),
        token_url: format!("{}/api/token", vendor.uri()),
        scopes: vec!["read".into(), "users".into()],
        scope_separator: ",".into(),
        scope_param: "scope".into(),
        authorize_params: std::collections::BTreeMap::from([("owner".into(), "user".into())]),
        token_request: ApiTokenRequest::JsonBasic,
        token_response: Default::default(),
        serves_mcp,
        revocation_url: None,
        revocation: Revocation::Token,
        revokes: None,
        legacy_scopes: Default::default(),
    }
}

/// own-client:own-secret
const OWN_CLIENT_BASIC: &str = "Basic b3duLWNsaWVudDpvd24tc2VjcmV0";

pub(crate) async fn mount_api_token(vendor: &MockServer, token: &str, expires_in: i64, times: u64) {
    Mock::given(method("POST"))
        .and(path("/api/token"))
        .and(header_matcher("authorization", OWN_CLIENT_BASIC))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": token,
            "refresh_token": "api-refresh",
            "token_type": "bearer",
            "expires_in": expires_in,
        })))
        .expect(times)
        .mount(vendor)
        .await;
}

fn state_of(url: &str) -> String {
    Url::parse(url)
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == "state")
        .unwrap()
        .1
        .into_owned()
}

#[tokio::test]
async fn mcp_consent_chains_into_api_consent_and_export_returns_the_api_token() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    mount_api_token(&vendor, "api-token", 3600, 1).await;
    let (app, repository, _) = fixture_with_api(
        database.pool().clone(),
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
        Some(api_oauth(&vendor, false)),
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;

    let next = callback(&app, &state, "").await;
    assert!(
        next.starts_with(&format!("{}/api/authorize", vendor.uri())),
        "{next}"
    );
    let query: HashMap<_, _> = Url::parse(&next)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect();
    assert_eq!(query["client_id"], "own-client");
    assert_eq!(query["owner"], "user");
    assert_eq!(query["scope"], "read,users");

    let done = callback(&app, &state_of(&next), "").await;
    assert!(done.starts_with("https://customer.example/done"), "{done}");
    assert!(
        done.contains("status=connected") && done.contains("app_id=testapp"),
        "{done}"
    );

    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["accessToken"], "api-token");

    // The MCP gateway keeps using the MCP grant, not the API one.
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"result": {}})))
        .expect(1)
        .mount(&vendor)
        .await;
    let gateway = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/user-a/mcp/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(gateway.status(), StatusCode::OK);

    // The second grant never shows up as a connection of its own.
    let listed = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/users/user-a/connections")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let listed: Value =
        serde_json::from_slice(&listed.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");

    let deleted = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/v1/users/user-a/connections/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::OK);
    assert_eq!(export(&app, &key).await.0, StatusCode::NOT_FOUND);
    vendor.verify().await;
}

#[tokio::test]
async fn mcp_only_grant_on_an_api_app_exports_needs_reauth() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    let (app, repository, _) = fixture_with_api(
        database.pool().clone(),
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
        Some(api_oauth(&vendor, false)),
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    // The user stops at the API consent: the MCP grant is saved, the API one isn't.
    callback(&app, &state, "").await;
    // Listed as MCP only, the way export answers.
    assert_eq!(listed_access(&app, &key).await, vec![json!(["mcp"]); 3]);
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "needs_reauth");
    // Was a bug: a missing API grant marked the working MCP grant needs_reauth.
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"tools":[]}})),
        )
        .mount(&vendor)
        .await;
    let gateway = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/user-a/mcp/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(gateway.status(), StatusCode::OK);
}

#[tokio::test]
async fn one_token_app_skips_mcp_discovery_and_refreshes_at_the_api() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    mount_api_token(&vendor, "short-lived", 30, 2).await;
    let (app, repository, _) = fixture_with_api(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
        Some(api_oauth(&vendor, true)),
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (url, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        url.starts_with(&format!("{}/api/authorize", vendor.uri())),
        "{url}"
    );
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    // 30 seconds is inside the refresh window, so this export refreshes.
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["accessToken"], "short-lived");
    vendor.verify().await;
}

fn own_client_of(id: &str, secret: &str) -> Client {
    Client {
        id: id.into(),
        secret: Some(secret.to_owned().into()),
        kind: ClientRegistration::OwnApp,
    }
}

/// A user's grant from `own-client`, then the app moved to `new-client`
/// (`retired` holds what the deployment still has of the old one), and an
/// export that refreshes. Only the client that minted a refresh token may
/// refresh it, as at Google; any other client is refused with invalid_client.
async fn export_after_client_move(retired: Vec<Client>) -> (StatusCode, Value, String, MockServer) {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(header_matcher("authorization", OWN_CLIENT_BASIC))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "refreshed-token", "token_type": "Bearer",
            "expires_in": 3600, "scope": "read"
        })))
        .with_priority(1)
        .mount(&vendor)
        .await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": "invalid_client", "error_description": "Unauthorized"
        })))
        .with_priority(2)
        .mount(&vendor)
        .await;
    let (app, repository, apps) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    let (moved, _, _) = fixture_retiring(
        database.pool().clone(),
        apps.to_vec(),
        HashMap::from([("testapp".into(), own_client_of("new-client", "new-secret"))]),
        HashMap::from([("testapp".into(), retired)]),
        "https://connect.example",
        None,
    );
    let (status, body) = export(&moved, &key).await;
    let customer_id = repository.authenticate(&key).await.unwrap();
    let connections = repository.list(customer_id, "user-a").await.unwrap();
    (status, body, connections[0].status.to_string(), vendor)
}

// Was a bug: Docs and Sheets moved to Drive's OAuth client (2026-12-05), and
// every older grant refreshed with its own client id and the new client's
// secret; Google refused, and export answered 502 (Connect is unavailable).
#[tokio::test]
async fn a_grant_from_a_retired_own_client_refreshes_with_that_client() {
    let (status, body, connection, _) =
        export_after_client_move(vec![own_client_of("own-client", "own-secret")]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    assert_eq!(connection, "active");
}

#[tokio::test]
async fn a_grant_from_an_own_client_connect_no_longer_holds_needs_reauth() {
    let (status, body, connection, vendor) = export_after_client_move(Vec::new()).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"], "needs_reauth");
    assert_eq!(connection, "needs_reauth");
    // Never sent with a client that can't refresh it.
    let refreshes = vendor
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|request| {
            String::from_utf8_lossy(&request.body).contains("grant_type=refresh_token")
        })
        .count();
    assert_eq!(refreshes, 0);
}

/// A grant on an `[api]` flow that serves the MCP, consented when the flow
/// asked for `read` and `users`; then the flow asks for `read.public` and
/// `read.private` instead of `read`, with or without `read` declared as the
/// older scope covering them.
async fn export_after_scope_split(legacy: bool) -> (StatusCode, Value, String) {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    mount_api_token(&vendor, "api-token", 3600, 1).await;
    let (app, repository, _) = fixture_with_api(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
        Some(api_oauth(&vendor, true)),
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    let split = ApiOAuth {
        scopes: vec!["read.private".into(), "read.public".into(), "users".into()],
        legacy_scopes: if legacy {
            std::collections::BTreeMap::from([(
                "read".into(),
                vec!["read.private".into(), "read.public".into()],
            )])
        } else {
            Default::default()
        },
        ..api_oauth(&vendor, true)
    };
    let (split_app, _, _) = fixture_with_api(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
        Some(split),
    );
    let (status, body) = export(&split_app, &key).await;
    let customer_id = repository.authenticate(&key).await.unwrap();
    let connections = repository.list(customer_id, "user-a").await.unwrap();
    (status, body, connections[0].status.to_string())
}

// Was a bug: Slack's flow swapped search:read for the granular Real-time
// Search scopes (2026-12-05), and export called every older grant
// needs_reauth and marked it so, though search.messages still serves it.
#[tokio::test]
async fn a_grant_holding_an_older_covering_scope_stays_current() {
    let (status, body, connection) = export_after_scope_split(true).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "api-token");
    assert_eq!(connection, "active");
}

#[tokio::test]
async fn a_grant_missing_a_scope_nothing_it_holds_covers_needs_reauth() {
    let (status, body, connection) = export_after_scope_split(false).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"], "needs_reauth");
    assert_eq!(connection, "needs_reauth");
}

#[tokio::test]
async fn invalid_grant_marks_connection_needs_reauth() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, true, 1).await;
    let (app, repository, _) = fixture(
        pool,
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "needs_reauth");
    let customer_id = repository.authenticate(&key).await.unwrap();
    let connections = repository.list(customer_id, "user-a").await.unwrap();
    assert_eq!(connections[0].status.to_string(), "needs_reauth");
    vendor.verify().await;
}

// Was a bug: invalid_client and unauthorized_client left purged DCR grants active forever.
#[tokio::test]
async fn dcr_client_errors_need_reauth_but_own_app_errors_are_upstream() {
    for (kind, vendor_error, expected) in [
        (
            ClientRegistration::Dcr,
            "invalid_client",
            StatusCode::CONFLICT,
        ),
        (
            ClientRegistration::Dcr,
            "unauthorized_client",
            StatusCode::CONFLICT,
        ),
        (
            ClientRegistration::OwnApp,
            "invalid_client",
            StatusCode::BAD_GATEWAY,
        ),
    ] {
        let database = TestDatabase::new().await;
        let vendor = vendor_server(kind, 30, false, 0).await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(body_string_contains("grant_type=refresh_token"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error":vendor_error})))
            .with_priority(1)
            .expect(1)
            .mount(&vendor)
            .await;
        let (app, repository, _) = fixture(
            database.pool().clone(),
            &vendor,
            kind,
            "https://connect.example",
        );
        let key = repository
            .create_customer_with_origins("Macro", &["https://customer.example".into()])
            .await
            .unwrap();
        let (_, state) = start(&app, &key, "https://customer.example/done").await;
        assert!(
            callback(&app, &state, "")
                .await
                .contains("status=connected")
        );
        let (status, _) = export(&app, &key).await;
        assert_eq!(status, expected, "{vendor_error:?} for {kind:?}");
        let customer_id = repository.authenticate(&key).await.unwrap();
        let connections = repository.list(customer_id, "user-a").await.unwrap();
        assert_eq!(
            connections[0].status.to_string(),
            if kind == ClientRegistration::Dcr {
                "needs_reauth"
            } else {
                "active"
            }
        );
        vendor.verify().await;
    }
}

// Was a bug: a 503 whose body named a dead-grant error ended the grant. The
// nightly fuzz found it with unauthorized_client under a 503. A 429 is the
// vendor failing too.
#[tokio::test]
async fn a_dead_grant_error_ends_the_grant_only_under_a_client_error_status() {
    for (vendor_status, vendor_error, expected) in [
        (503, "unauthorized_client", StatusCode::BAD_GATEWAY),
        (503, "invalid_grant", StatusCode::BAD_GATEWAY),
        (500, "invalid_client", StatusCode::BAD_GATEWAY),
        (429, "invalid_grant", StatusCode::BAD_GATEWAY),
        (401, "unauthorized_client", StatusCode::CONFLICT),
        (400, "invalid_grant", StatusCode::CONFLICT),
    ] {
        let database = TestDatabase::new().await;
        let vendor = vendor_server(ClientRegistration::Dcr, 30, false, 0).await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(body_string_contains("grant_type=refresh_token"))
            .respond_with(
                ResponseTemplate::new(vendor_status).set_body_json(json!({"error":vendor_error})),
            )
            .with_priority(1)
            // A vendor failing is tried four times; a refusal once.
            .expect(if vendor_status >= 429 { 4 } else { 1 })
            .mount(&vendor)
            .await;
        let (app, repository, _) = fixture(
            database.pool().clone(),
            &vendor,
            ClientRegistration::Dcr,
            "https://connect.example",
        );
        let key = repository
            .create_customer_with_origins("Macro", &["https://customer.example".into()])
            .await
            .unwrap();
        let (_, state) = start(&app, &key, "https://customer.example/done").await;
        assert!(
            callback(&app, &state, "")
                .await
                .contains("status=connected")
        );
        let (status, _) = export(&app, &key).await;
        assert_eq!(status, expected, "{vendor_error:?} under {vendor_status}");
        let customer_id = repository.authenticate(&key).await.unwrap();
        let connections = repository.list(customer_id, "user-a").await.unwrap();
        assert_eq!(
            connections[0].status.to_string(),
            if expected == StatusCode::CONFLICT {
                "needs_reauth"
            } else {
                "active"
            },
            "{vendor_error:?} under {vendor_status}"
        );
        vendor.verify().await;
    }
}

// Was a bug: HighLevel refused a dead grant's refresh with a 400 whose body
// named no RFC 6749 error. The grant stayed active and every export answered
// 502 oauth_failed, which Connect's client reports as Connect unavailable.
#[tokio::test]
async fn a_refusal_in_no_rfc_shape_needs_reauth() {
    for body in [
        json!({"error": "UnAuthorized!", "error_description": "Invalid refresh token"}),
        json!({"statusCode": 400, "message": "Bad Request"}),
    ] {
        let database = TestDatabase::new().await;
        let vendor = vendor_server(ClientRegistration::Dcr, 30, false, 0).await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(body_string_contains("grant_type=refresh_token"))
            .respond_with(ResponseTemplate::new(400).set_body_json(body.clone()))
            .with_priority(1)
            .expect(1)
            .mount(&vendor)
            .await;
        let (app, repository, _) = fixture(
            database.pool().clone(),
            &vendor,
            ClientRegistration::Dcr,
            "https://connect.example",
        );
        let key = repository
            .create_customer_with_origins("Macro", &["https://customer.example".into()])
            .await
            .unwrap();
        let (_, state) = start(&app, &key, "https://customer.example/done").await;
        assert!(
            callback(&app, &state, "")
                .await
                .contains("status=connected")
        );
        let (status, exported) = export(&app, &key).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(exported["error"], "needs_reauth", "{body}");
        let customer_id = repository.authenticate(&key).await.unwrap();
        let connections = repository.list(customer_id, "user-a").await.unwrap();
        assert_eq!(connections[0].status.to_string(), "needs_reauth", "{body}");
        vendor.verify().await;
    }
}

/// Apps on one vendor, each `(app id, OAuth client id)`, the way Google's
/// catalog apps share clients. Every app revokes at the vendor's `/revoke`.
fn vendor_apps_fixture(
    pool: sqlx::PgPool,
    vendor: &MockServer,
    apps: &[(&str, &str)],
) -> (axum::Router, Arc<PostgresRepository>) {
    let revocation_url = format!("{}/revoke", vendor.uri());
    vendor_apps_revoking_at(pool, vendor, apps, &revocation_url, Revocation::Token)
}

fn vendor_apps_revoking_at(
    pool: sqlx::PgPool,
    vendor: &MockServer,
    apps: &[(&str, &str)],
    revocation_url: &str,
    revocation: Revocation,
) -> (axum::Router, Arc<PostgresRepository>) {
    vendor_apps_on_client(
        pool,
        vendor,
        apps,
        revocation_url,
        revocation,
        ClientRegistration::OwnApp,
    )
}

/// As `vendor_apps_revoking_at`, with `kind` the apps' client: an own app's
/// has a secret, a CIMD client none.
fn vendor_apps_on_client(
    pool: sqlx::PgPool,
    vendor: &MockServer,
    apps: &[(&str, &str)],
    revocation_url: &str,
    revocation: Revocation,
    kind: ClientRegistration,
) -> (axum::Router, Arc<PostgresRepository>) {
    vendor_apps_revoking(
        pool,
        vendor,
        apps,
        revocation_url,
        revocation,
        kind,
        connect_registry::Revokes::Token,
    )
}

/// As `vendor_apps_on_client`, with `revokes` what one revoke kills.
fn vendor_apps_revoking(
    pool: sqlx::PgPool,
    vendor: &MockServer,
    apps: &[(&str, &str)],
    revocation_url: &str,
    revocation: Revocation,
    kind: ClientRegistration,
    revokes: connect_registry::Revokes,
) -> (axum::Router, Arc<PostgresRepository>) {
    vendor_apps_shared(
        pool,
        vendor,
        apps,
        revocation_url,
        revocation,
        kind,
        revokes,
        None,
    )
}

/// As `vendor_apps_revoking`, on a deployment whose vendor apps
/// `shared_with` also uses.
#[allow(clippy::too_many_arguments)]
fn vendor_apps_shared(
    pool: sqlx::PgPool,
    vendor: &MockServer,
    apps: &[(&str, &str)],
    revocation_url: &str,
    revocation: Revocation,
    kind: ClientRegistration,
    revokes: connect_registry::Revokes,
    shared_with: Option<&str>,
) -> (axum::Router, Arc<PostgresRepository>) {
    let own_apps = apps
        .iter()
        .filter(|_| kind == ClientRegistration::OwnApp)
        .map(|(id, client)| {
            let client = Client {
                id: (*client).to_owned(),
                secret: Some("own-secret".to_owned().into()),
                kind: ClientRegistration::OwnApp,
            };
            ((*id).to_owned(), client)
        })
        .collect();
    let apps = apps
        .iter()
        .map(|(id, _)| App {
            id: AppId::parse(id).unwrap(),
            name: (*id).into(),
            description: "Test MCP".into(),
            access: vec![Access::Mcp],
            connector: connect_registry::Connector::VendorMcp,
            mcp_url: format!("{}/mcp", vendor.uri()),
            client_registration: kind,
            customer_app: false,
            scopes: vec!["read".into()],
            authorize_params: std::collections::BTreeMap::new(),
            revocation_url: Some(revocation_url.to_owned()),
            revocation,
            revokes: Some(revokes),
            consent_revokes: None,
            api: None,
            api_key: None,
            org_setup: None,
            tenant: None,
            superseded_by: None,
            pipedream_app_slugs: vec![],
            status: Status::Live,
            probed: NaiveDate::from_ymd_opt(2026, 11, 6).unwrap(),
            icon_svg: None,
            refresh_token_expires_in: None,
        })
        .collect();
    let (router, repository, _) =
        fixture_sharing(pool, apps, own_apps, "https://connect.example", shared_with);
    (router, repository)
}

async fn customer(repository: &PostgresRepository) -> connect_core::domain::CustomerApiKey {
    repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap()
}

async fn connect(app: &axum::Router, key: &str, user: &str, app_id: &str) {
    let response = app.clone().oneshot(Request::builder().method(Method::POST).uri("/v1/connect-sessions")
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"external_user_id":user,"app_id":app_id,"redirect_url":"https://customer.example/done"}).to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let path = Url::parse(body["connect_url"].as_str().unwrap())
        .unwrap()
        .path()
        .to_owned();
    let response = app
        .clone()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let state = state_of(response.headers()[header::LOCATION].to_str().unwrap());
    assert!(callback(app, &state, "").await.contains("status=connected"));
}

async fn disconnect(
    app: &axum::Router,
    key: &str,
    user: &str,
    app_id: &str,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/v1/users/{user}/connections/{app_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn connected_apps(app: &axum::Router, key: &str, user: &str) -> Vec<String> {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/v1/users/{user}/connections"))
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let mut apps: Vec<String> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|connection| connection["appId"].as_str().unwrap().to_owned())
        .collect();
    apps.sort();
    apps
}

/// Answers revocations of the refresh token, and insists on `times` of them.
async fn mount_revoke(vendor: &MockServer, status: u16, times: u64) {
    Mock::given(method("POST"))
        .and(path("/revoke"))
        .and(body_string_contains("token=refresh-secret"))
        .respond_with(
            ResponseTemplate::new(status).set_body_string("refresh-secret first-token echoed"),
        )
        .expect(times)
        .mount(vendor)
        .await;
}

#[tokio::test]
async fn disconnect_revokes_only_on_the_users_last_live_connection_on_a_client() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, repository) = vendor_apps_fixture(
        database.pool().clone(),
        &vendor,
        &[
            ("gmail", "shared"),
            ("calendar", "shared"),
            ("drive", "alone"),
        ],
    );
    let key = customer(&repository).await;
    for app_id in ["gmail", "calendar", "drive"] {
        connect(&app, &key, "user-a", app_id).await;
    }

    // Gmail goes, Calendar holds the shared client's grant open: no call at all.
    let (status, body) = disconnect(&app, &key, "user-a", "gmail").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vendorGrantRevoked"], false);
    assert_eq!(
        vendor
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|request| request.url.path() == "/revoke")
            .count(),
        0
    );
    assert_eq!(
        connected_apps(&app, &key, "user-a").await,
        ["calendar", "drive"]
    );

    // Drive is alone on its client, so it revokes with Calendar still live.
    mount_revoke(&vendor, 200, 2).await;
    let (status, body) = disconnect(&app, &key, "user-a", "drive").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vendorGrantRevoked"], true);
    assert_eq!(connected_apps(&app, &key, "user-a").await, ["calendar"]);

    // Calendar is now the last on the shared client.
    let (status, body) = disconnect(&app, &key, "user-a", "calendar").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vendorGrantRevoked"], true);
    assert!(connected_apps(&app, &key, "user-a").await.is_empty());
    vendor.verify().await;
}

#[tokio::test]
async fn another_users_connection_on_the_client_does_not_hold_the_grant() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    mount_revoke(&vendor, 200, 1).await;
    let (app, repository) =
        vendor_apps_fixture(database.pool().clone(), &vendor, &[("gmail", "shared")]);
    let key = customer(&repository).await;
    let other_key = customer(&repository).await;
    connect(&app, &key, "user-a", "gmail").await;
    connect(&app, &key, "user-b", "gmail").await;
    connect(&app, &other_key, "user-a", "gmail").await;

    let (_, body) = disconnect(&app, &key, "user-a", "gmail").await;
    assert_eq!(body["vendorGrantRevoked"], true);
    assert_eq!(connected_apps(&app, &key, "user-b").await, ["gmail"]);
    assert_eq!(connected_apps(&app, &other_key, "user-a").await, ["gmail"]);
    vendor.verify().await;
}

/// The next consent's token answer names the vendor user `sub` in an ID
/// token, as Google's does once a consent asks for `openid`.
async fn next_consent_is(vendor: &MockServer, sub: &str) {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let claims = URL_SAFE_NO_PAD.encode(json!({"sub": sub, "aud": "own"}).to_string());
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "first-token", "refresh_token": "refresh-secret",
            "token_type": "Bearer", "expires_in": 3600, "scope": "read openid",
            "id_token": format!("e30.{claims}.c2ln"),
        })))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(vendor)
        .await;
}

fn revokes(requests: &[wiremock::Request]) -> usize {
    requests
        .iter()
        .filter(|request| request.url.path() == "/revoke")
        .count()
}

/// Google's revoke takes the user's whole grant to the project, so on
/// 2026-11-18 a disconnect of one customer's Google connection would have
/// killed every other customer's connection of the same Google account, as
/// Slack's did. Another live connection of the same vendor user, on any app
/// revoking at the same endpoint, keeps the grant; another user's doesn't.
#[tokio::test]
async fn a_whole_grant_revoke_waits_for_the_vendor_users_last_connection() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let revocation_url = format!("{}/revoke", vendor.uri());
    let (app, repository) = vendor_apps_revoking(
        database.pool().clone(),
        &vendor,
        &[("drive", "google"), ("gmail", "google")],
        &revocation_url,
        Revocation::Token,
        ClientRegistration::OwnApp,
        connect_registry::Revokes::Grant,
    );
    let macro_key = customer(&repository).await;
    let other_key = customer(&repository).await;
    next_consent_is(&vendor, "google-user-1").await;
    connect(&app, &macro_key, "ann", "drive").await;
    next_consent_is(&vendor, "google-user-1").await;
    connect(&app, &other_key, "ann-elsewhere", "gmail").await;
    next_consent_is(&vendor, "google-user-2").await;
    connect(&app, &other_key, "bob", "drive").await;

    // Ann's Google account is still connected under the other customer.
    let (status, body) = disconnect(&app, &macro_key, "ann", "drive").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vendorGrantRevoked"], false);
    assert_eq!(revokes(&vendor.received_requests().await.unwrap()), 0);
    assert_eq!(
        connected_apps(&app, &other_key, "ann-elsewhere").await,
        ["gmail"]
    );

    // Bob is another Google account: his grant is his alone.
    mount_revoke(&vendor, 200, 2).await;
    let (_, body) = disconnect(&app, &other_key, "bob", "drive").await;
    assert_eq!(body["vendorGrantRevoked"], true);
    // Ann's last connection revokes.
    let (_, body) = disconnect(&app, &other_key, "ann-elsewhere", "gmail").await;
    assert_eq!(body["vendorGrantRevoked"], true);
    vendor.verify().await;
}

/// Dev and prod share Google's project (and Slack's and Meta's apps), and
/// neither sees the other's connections. Google's revoke of one refresh
/// token ends every other one the same user gave the client (live,
/// 2026-11-18), so a dev disconnect would end that user's prod connections:
/// a deployment that shares its whole-grant apps never sends those revokes.
/// Token-only revokes still go out.
#[tokio::test]
async fn a_deployment_sharing_its_vendor_apps_leaves_whole_grants_for_the_other() {
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let revocation_url = format!("{}/revoke", vendor.uri());
    let prod_database = TestDatabase::new().await;
    let (prod, prod_repository) = vendor_apps_revoking(
        prod_database.pool().clone(),
        &vendor,
        &[("drive", "google")],
        &revocation_url,
        Revocation::Token,
        ClientRegistration::OwnApp,
        connect_registry::Revokes::Grant,
    );
    let dev_database = TestDatabase::new().await;
    let (dev, dev_repository) = vendor_apps_shared(
        dev_database.pool().clone(),
        &vendor,
        &[("drive", "google")],
        &revocation_url,
        Revocation::Token,
        ClientRegistration::OwnApp,
        connect_registry::Revokes::Grant,
        Some("prod"),
    );
    let prod_key = customer(&prod_repository).await;
    let dev_key = customer(&dev_repository).await;
    next_consent_is(&vendor, "google-user-1").await;
    connect(&prod, &prod_key, "ann", "drive").await;
    next_consent_is(&vendor, "google-user-1").await;
    connect(&dev, &dev_key, "ann", "drive").await;

    // Dev is alone with Ann's grant as far as it can see, and still keeps it.
    let (status, body) = disconnect(&dev, &dev_key, "ann", "drive").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vendorGrantRevoked"], false);
    assert_eq!(revokes(&vendor.received_requests().await.unwrap()), 0);
    assert_eq!(connected_apps(&prod, &prod_key, "ann").await, ["drive"]);

    // Prod's disconnect of its last connection revokes as before.
    mount_revoke(&vendor, 200, 1).await;
    let (_, body) = disconnect(&prod, &prod_key, "ann", "drive").await;
    assert_eq!(body["vendorGrantRevoked"], true);
    vendor.verify().await;

    // A token-only revoke on the sharing deployment still goes out.
    let token_vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let token_database = TestDatabase::new().await;
    let (token_dev, token_repository) = vendor_apps_shared(
        token_database.pool().clone(),
        &token_vendor,
        &[("notion", "notion")],
        &format!("{}/revoke", token_vendor.uri()),
        Revocation::Token,
        ClientRegistration::OwnApp,
        connect_registry::Revokes::Token,
        Some("prod"),
    );
    let key = customer(&token_repository).await;
    connect(&token_dev, &key, "ann", "notion").await;
    mount_revoke(&token_vendor, 200, 1).await;
    let (_, body) = disconnect(&token_dev, &key, "ann", "notion").await;
    assert_eq!(body["vendorGrantRevoked"], true);
    token_vendor.verify().await;
}

/// A consent whose token answer names no vendor user can't be told apart:
/// while it's live, a whole-grant revoke of anyone in its group waits, and
/// alone it still revokes.
#[tokio::test]
async fn an_unknown_vendor_user_holds_a_whole_grant_until_it_is_alone() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let revocation_url = format!("{}/revoke", vendor.uri());
    let (app, repository) = vendor_apps_revoking(
        database.pool().clone(),
        &vendor,
        &[("drive", "google")],
        &revocation_url,
        Revocation::Token,
        ClientRegistration::OwnApp,
        connect_registry::Revokes::Grant,
    );
    let key = customer(&repository).await;
    connect(&app, &key, "legacy", "drive").await;
    next_consent_is(&vendor, "google-user-1").await;
    connect(&app, &key, "ann", "drive").await;

    let (_, body) = disconnect(&app, &key, "ann", "drive").await;
    assert_eq!(body["vendorGrantRevoked"], false);
    assert_eq!(revokes(&vendor.received_requests().await.unwrap()), 0);
    mount_revoke(&vendor, 200, 1).await;
    let (_, body) = disconnect(&app, &key, "legacy", "drive").await;
    assert_eq!(body["vendorGrantRevoked"], true);
    vendor.verify().await;
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn a_connection_needing_reauth_does_not_hold_the_grant() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    mount_revoke(&vendor, 200, 1).await;
    let (app, repository) = vendor_apps_fixture(
        database.pool().clone(),
        &vendor,
        &[("gmail", "shared"), ("calendar", "shared")],
    );
    let key = customer(&repository).await;
    connect(&app, &key, "user-a", "gmail").await;
    connect(&app, &key, "user-a", "calendar").await;
    sqlx::query("UPDATE connections SET status = 'needs_reauth' WHERE app_id = 'calendar'")
        .execute(database.pool())
        .await
        .unwrap();

    let (_, body) = disconnect(&app, &key, "user-a", "gmail").await;
    assert_eq!(body["vendorGrantRevoked"], true);
    vendor.verify().await;
}

#[tokio::test]
async fn concurrent_disconnects_on_a_client_revoke_once() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    mount_revoke(&vendor, 200, 1).await;
    let (app, repository) = vendor_apps_fixture(
        database.pool().clone(),
        &vendor,
        &[("gmail", "shared"), ("calendar", "shared")],
    );
    let key = customer(&repository).await;
    connect(&app, &key, "user-a", "gmail").await;
    connect(&app, &key, "user-a", "calendar").await;

    let (first, second) = tokio::join!(
        disconnect(&app, &key, "user-a", "gmail"),
        disconnect(&app, &key, "user-a", "calendar"),
    );
    assert_eq!((first.0, second.0), (StatusCode::OK, StatusCode::OK));
    assert!(connected_apps(&app, &key, "user-a").await.is_empty());
    vendor.verify().await;
}

#[derive(Clone, Default)]
struct CapturedLogs(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for CapturedLogs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn failed_revoke_still_disconnects_and_logs_no_tokens() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    // A vendor failing is tried three times.
    mount_revoke(&vendor, 503, 3).await;
    let (app, repository) =
        vendor_apps_fixture(database.pool().clone(), &vendor, &[("gmail", "shared")]);
    let key = customer(&repository).await;
    connect(&app, &key, "user-a", "gmail").await;

    let logs = CapturedLogs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let (status, body) = {
        let _guard = tracing::subscriber::set_default(subscriber);
        disconnect(&app, &key, "user-a", "gmail").await
    };

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vendorGrantRevoked"], false);
    assert!(connected_apps(&app, &key, "user-a").await.is_empty());
    let logs = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("revocation failed"), "{logs}");
    assert!(logs.contains("503"), "{logs}");
    assert!(!logs.contains("refresh-secret"), "{logs}");
    assert!(!logs.contains("first-token"), "{logs}");
    vendor.verify().await;
}

#[tokio::test]
async fn unreachable_revocation_endpoint_still_disconnects() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let closed_port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (app, repository) = vendor_apps_revoking_at(
        database.pool().clone(),
        &vendor,
        &[("gmail", "shared")],
        &format!("http://127.0.0.1:{closed_port}/revoke"),
        Revocation::Token,
    );
    let key = customer(&repository).await;
    connect(&app, &key, "user-a", "gmail").await;

    let (status, body) = disconnect(&app, &key, "user-a", "gmail").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vendorGrantRevoked"], false);
    assert!(connected_apps(&app, &key, "user-a").await.is_empty());
}

#[tokio::test]
async fn disconnect_of_a_missing_connection_is_not_found_and_calls_nobody() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    mount_revoke(&vendor, 200, 0).await;
    let (app, repository) =
        vendor_apps_fixture(database.pool().clone(), &vendor, &[("gmail", "shared")]);
    let key = customer(&repository).await;

    let (status, _) = disconnect(&app, &key, "user-a", "gmail").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    vendor.verify().await;
}

/// Connects user-a to `app` on a client of `kind`, then disconnects with the
/// vendor revoking at `revocation_path` in `style`, which `respond` answers.
/// Returns `vendorGrantRevoked` and the requests the vendor saw there.
async fn disconnect_revoking(
    kind: ClientRegistration,
    style: Revocation,
    revocation_path: &str,
    respond: ResponseTemplate,
) -> (Value, Vec<wiremock::Request>) {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(kind, 3600, false, 0).await;
    let served = revocation_path.replace("{client_id}", "shared");
    Mock::given(path(served.as_str()))
        .respond_with(respond)
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, repository) = vendor_apps_on_client(
        database.pool().clone(),
        &vendor,
        &[("testapp", "shared")],
        &format!("{}{revocation_path}", vendor.uri()),
        style,
        kind,
    );
    let key = customer(&repository).await;
    connect(&app, &key, "user-a", "testapp").await;

    let (status, body) = disconnect(&app, &key, "user-a", "testapp").await;
    assert_eq!(status, StatusCode::OK);
    assert!(connected_apps(&app, &key, "user-a").await.is_empty());
    vendor.verify().await;
    let revocations = vendor
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|request| request.url.path() == served)
        .collect();
    (body["vendorGrantRevoked"].clone(), revocations)
}

fn form_of(request: &wiremock::Request) -> HashMap<String, String> {
    url::form_urlencoded::parse(&request.body)
        .into_owned()
        .collect()
}

fn header_of<'a>(request: &'a wiremock::Request, name: &str) -> Option<&'a str> {
    request
        .headers
        .get(name)
        .map(|value| value.to_str().unwrap())
}

#[tokio::test]
async fn rfc_7009_revocation_authenticates_a_client_with_a_secret() {
    let (revoked, requests) = disconnect_revoking(
        ClientRegistration::OwnApp,
        Revocation::Rfc7009,
        "/revoke",
        ResponseTemplate::new(200),
    )
    .await;
    assert_eq!(revoked, true);
    let request = &requests[0];
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(
        header_of(request, "authorization"),
        Some(format!("Basic {}", STANDARD.encode("shared:own-secret")).as_str())
    );
    let form = form_of(request);
    assert_eq!(form["token"], "refresh-secret");
    assert_eq!(form["token_type_hint"], "refresh_token");
    assert!(!form.contains_key("client_id"), "{form:?}");
    assert!(!form.contains_key("client_secret"), "{form:?}");
}

#[tokio::test]
async fn rfc_7009_revocation_names_a_public_client_in_the_form() {
    let (revoked, requests) = disconnect_revoking(
        ClientRegistration::Cimd,
        Revocation::Rfc7009,
        "/revoke",
        ResponseTemplate::new(200),
    )
    .await;
    assert_eq!(revoked, true);
    let request = &requests[0];
    assert_eq!(header_of(request, "authorization"), None);
    let form = form_of(request);
    assert_eq!(form["token"], "refresh-secret");
    assert_eq!(form["token_type_hint"], "refresh_token");
    assert!(
        form["client_id"].ends_with("/client-metadata.json"),
        "{form:?}"
    );
}

#[tokio::test]
async fn slack_revocation_that_answers_not_ok_has_not_revoked() {
    let (revoked, requests) = disconnect_revoking(
        ClientRegistration::OwnApp,
        Revocation::Slack,
        "/api/auth.revoke",
        ResponseTemplate::new(200).set_body_json(json!({"ok": false, "error": "invalid_auth"})),
    )
    .await;
    assert_eq!(revoked, false);
    assert_eq!(form_of(&requests[0])["token"], "refresh-secret");

    let (revoked, _) = disconnect_revoking(
        ClientRegistration::OwnApp,
        Revocation::Slack,
        "/api/auth.revoke",
        ResponseTemplate::new(200).set_body_json(json!({"ok": true, "revoked": true})),
    )
    .await;
    assert_eq!(revoked, true);
}

#[tokio::test]
async fn meta_revocation_deletes_permissions_with_the_access_token_as_bearer() {
    let (revoked, requests) = disconnect_revoking(
        ClientRegistration::OwnApp,
        Revocation::Meta,
        "/me/permissions",
        ResponseTemplate::new(200).set_body_json(json!({"success": true})),
    )
    .await;
    assert_eq!(revoked, true);
    let request = &requests[0];
    assert_eq!(request.method.as_str(), "DELETE");
    assert_eq!(
        header_of(request, "authorization"),
        Some("Bearer first-token")
    );
    assert_eq!(request.url.query(), None);
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn bearer_revocation_posts_the_access_token_as_bearer() {
    let (revoked, requests) = disconnect_revoking(
        ClientRegistration::OwnApp,
        Revocation::Bearer,
        "/2/auth/token/revoke",
        ResponseTemplate::new(200).set_body_string("null"),
    )
    .await;
    assert_eq!(revoked, true);
    let request = &requests[0];
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(
        header_of(request, "authorization"),
        Some("Bearer first-token")
    );
    assert_eq!(request.url.query(), None);
    assert!(request.body.is_empty());
}

#[tokio::test]
async fn github_revocation_deletes_the_grant_with_the_client_and_access_token() {
    let (revoked, requests) = disconnect_revoking(
        ClientRegistration::OwnApp,
        Revocation::Github,
        "/applications/{client_id}/grant",
        ResponseTemplate::new(204),
    )
    .await;
    assert_eq!(revoked, true);
    let request = &requests[0];
    assert_eq!(request.method.as_str(), "DELETE");
    assert_eq!(
        header_of(request, "authorization"),
        Some(format!("Basic {}", STANDARD.encode("shared:own-secret")).as_str())
    );
    assert_eq!(
        header_of(request, "accept"),
        Some("application/vnd.github+json")
    );
    assert!(header_of(request, "user-agent").is_some());
    assert_eq!(
        serde_json::from_slice::<Value>(&request.body).unwrap(),
        json!({"access_token": "first-token"})
    );
}

#[test]
fn customers_config_rejects_bad_keys_and_origins() {
    let key = format!("ck_{}_{}", uuid::Uuid::now_v7(), "a".repeat(43));
    let good = json!([{ "name": "Macro", "key": key, "origins": ["https://macro.example"] }]);
    let customers = crate::config::parse_customers(&good.to_string()).unwrap();
    assert_eq!(customers.len(), 1);
    assert_eq!(customers[0].origins, ["https://macro.example"]);
    for bad in [
        json!([{ "name": "Macro", "key": "ck_nope", "origins": [] }]),
        json!([{ "name": "Macro", "key": key, "origins": ["https://macro.example/path"] }]),
        json!([{ "name": "", "key": key, "origins": [] }]),
        json!({ "name": "Macro" }),
    ] {
        assert!(
            crate::config::parse_customers(&bad.to_string()).is_err(),
            "{bad}"
        );
    }
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn seeded_customer_authenticates_and_follows_config() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let repository = PostgresRepository::new(pool.clone());
    let text = format!("ck_{}_{}", uuid::Uuid::now_v7(), "b".repeat(43));
    let key = connect_core::domain::CustomerApiKey::new(text.clone()).unwrap();
    let origins = |id: uuid::Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Vec<String>>(
                "SELECT allowed_redirect_origins FROM customers WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };

    repository
        .seed_customer("Macro", &key, &["https://a.example".to_owned()])
        .await
        .unwrap();
    let customer_id = repository.authenticate(&text).await.unwrap();
    assert_eq!(origins(customer_id).await, ["https://a.example"]);

    // Seeding again is how a deploy changes origins: same customer, new list.
    repository
        .seed_customer(
            "Macro",
            &key,
            &[
                "https://a.example".to_owned(),
                "https://b.example".to_owned(),
            ],
        )
        .await
        .unwrap();
    assert_eq!(repository.authenticate(&text).await.unwrap(), customer_id);
    assert_eq!(
        origins(customer_id).await,
        ["https://a.example", "https://b.example"]
    );

    // A config key reusing a stored key id with another secret is refused.
    let (prefix, _) = text.rsplit_once('_').unwrap();
    let forged =
        connect_core::domain::CustomerApiKey::new(format!("{prefix}_{}", "c".repeat(43))).unwrap();
    assert!(
        repository
            .seed_customer("Evil", &forged, &[])
            .await
            .is_err()
    );
    assert_eq!(origins(customer_id).await.len(), 2);
}

/// A vendor whose MCP and authorization servers live under each account's own
/// path, as Zendesk's live under each account's subdomain.
async fn tenant_vendor(tenant: &str) -> MockServer {
    tenant_vendor_with_expiry(tenant, 3600, 1, 0, 1).await
}

async fn tenant_vendor_with_expiry(
    tenant: &str,
    expires_in: i64,
    exchanges: u64,
    refreshes: u64,
    mcp_calls: u64,
) -> MockServer {
    let server = MockServer::start().await;
    let base = format!("{}/{tenant}", server.uri());
    Mock::given(method("GET"))
        .and(path(format!(
            "/.well-known/oauth-authorization-server/{tenant}/mcp"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issuer": base,
            "authorization_endpoint": format!("{base}/authorize"),
            "token_endpoint": format!("{base}/token"),
            "client_id_metadata_document_supported": true,
            "response_types_supported": ["code"],
            "code_challenge_methods_supported": ["S256"]
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/{tenant}/token")))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "tenant-token", "refresh_token": "tenant-refresh",
            "token_type": "Bearer", "expires_in": expires_in
        })))
        .expect(exchanges)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/{tenant}/token")))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "refreshed-tenant-token", "refresh_token": "next-tenant-refresh",
            "token_type": "Bearer", "expires_in": 3600
        })))
        .expect(refreshes)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/{tenant}/mcp")))
        .and(header_matcher("authorization", "Bearer tenant-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "jsonrpc": "2.0", "id": 1, "result": {"tools": []}
        })))
        .expect(mcp_calls)
        .mount(&server)
        .await;
    server
}

fn tenant_app(vendor: &MockServer) -> App {
    App {
        id: AppId::parse("testapp").unwrap(),
        name: "Test".into(),
        description: "Test MCP".into(),
        access: vec![Access::Mcp],
        connector: connect_registry::Connector::VendorMcp,
        mcp_url: format!("{}/{{tenant}}/mcp", vendor.uri()),
        client_registration: ClientRegistration::Cimd,
        customer_app: false,
        scopes: vec![],
        authorize_params: Default::default(),
        revocation_url: None,
        revocation: Revocation::Token,
        revokes: None,
        consent_revokes: None,
        api: None,
        api_key: None,
        org_setup: None,
        tenant: Some(connect_registry::Tenant {
            label: "Test subdomain".into(),
            help: "The first part of your Test address.".into(),
            byo: None,
            choices: vec![],
            legacy: None,
        }),
        superseded_by: None,
        pipedream_app_slugs: vec![],
        status: Status::Live,
        probed: NaiveDate::from_ymd_opt(2026, 11, 11).unwrap(),
        icon_svg: None,
        refresh_token_expires_in: None,
    }
}

#[tokio::test]
async fn tenant_app_asks_for_the_account_and_uses_its_servers_end_to_end() {
    let database = TestDatabase::new().await;
    let vendor = tenant_vendor("acme").await;
    let app = tenant_app(&vendor);
    let (app, repository, _) = fixture_from(
        database.pool().clone(),
        vec![app],
        HashMap::new(),
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let response = app.clone().oneshot(Request::builder().method(Method::POST).uri("/v1/connect-sessions")
        .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"external_user_id":"user-a","app_id":"testapp","redirect_url":"https://customer.example/done"}).to_string())).unwrap()).await.unwrap();
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let path = Url::parse(body["connect_url"].as_str().unwrap())
        .unwrap()
        .path()
        .to_owned();

    // The page asks for the account before anything goes to the vendor.
    let (status, page) = connect_page(&app, &path).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Test subdomain"));
    assert!(page.contains(r#"name=tenant value="""#));

    // Not an account: the page again, with what was typed, escaped.
    let response = post_customer_app(&app, &path, "tenant=%3Cb%3E.evil").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let page = String::from_utf8(body.to_vec()).unwrap();
    assert!(page.contains("That isn't a Test subdomain."));
    assert!(page.contains("&lt;b&gt;.evil"));

    // An account: consent at that account's authorization server.
    let response = post_customer_app(&app, &path, "tenant=ACME").await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let authorization_url = response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(
        authorization_url.starts_with(&format!("{}/acme/authorize?", vendor.uri())),
        "{authorization_url}"
    );
    assert!(
        callback(&app, &state_of(&authorization_url), "")
            .await
            .contains("status=connected")
    );

    // A used session expires; another session offers the account it used.
    let next_path = new_connect_path(&app, &key).await;
    let (_, page) = connect_page(&app, &next_path).await;
    assert!(page.contains(r#"name=tenant value="acme""#));

    Mock::given(method("GET"))
        .and(wiremock::matchers::path(
            "/.well-known/oauth-authorization-server/other/mcp",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issuer": format!("{}/other", vendor.uri()),
            "authorization_endpoint": format!("{}/other/authorize", vendor.uri()),
            "token_endpoint": format!("{}/other/token", vendor.uri()),
            "client_id_metadata_document_supported": true,
            "response_types_supported": ["code"],
            "code_challenge_methods_supported": ["S256"]
        })))
        .mount(&vendor)
        .await;
    Mock::given(method("POST"))
        .and(wiremock::matchers::path("/other/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token":"other-token","refresh_token":"other-refresh",
            "token_type":"Bearer","expires_in":3600
        })))
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(method("POST"))
        .and(wiremock::matchers::path("/other/mcp"))
        .and(header_matcher("authorization", "Bearer other-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "jsonrpc":"2.0","id":1,"result":{"tools":[]}
        })))
        .expect(1)
        .mount(&vendor)
        .await;
    // Was a bug: entering a new tenant changed the live connection before consent.
    let response = post_customer_app(&app, &next_path, "tenant=OTHER").await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let other_state = state_of(response.headers()[header::LOCATION].to_str().unwrap());

    // The gateway forwards to that account's MCP server.
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/user-a/mcp/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ACCEPT, "application/json, text/event-stream")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        callback(&app, &other_state, "")
            .await
            .contains("status=connected")
    );
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/user-a/mcp/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ACCEPT, "application/json, text/event-stream")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    vendor.verify().await;
}

/// Datadog's shape: the account is a site picked from a list, its admin's
/// steps come next with that site's own settings page, and a connection made
/// before the app asked for a site keeps the site it always meant.
#[tokio::test]
async fn tenant_choice_app_picks_a_site_shows_its_setup_then_uses_its_server() {
    let database = TestDatabase::new().await;
    let vendor = tenant_vendor_with_expiry("acme", 3600, 1, 0, 2).await;
    let mut testapp = tenant_app(&vendor);
    let choice = |value: &str, settings_url: &str| connect_registry::TenantChoice {
        value: value.into(),
        label: format!("Site {value}"),
        settings_url: Some(settings_url.into()),
    };
    testapp.tenant = Some(connect_registry::Tenant {
        label: "Test site".into(),
        help: "The site your Test account is on.".into(),
        byo: None,
        choices: vec![
            choice("acme", "https://acme.example/settings"),
            choice("other", "https://other.example/settings"),
        ],
        legacy: Some("acme".into()),
    });
    testapp.org_setup = Some(OrgSetup {
        summary: "An admin allows Connect.".into(),
        steps: vec!["Open Settings > MCP.".into()],
        settings_url: "https://docs.example/setup".into(),
        required: true,
        allowlist: Some(OrgAllowlist::Callback),
    });
    let (app, repository, _) = fixture_from(
        database.pool().clone(),
        vec![testapp],
        HashMap::new(),
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let path = new_connect_path(&app, &key).await;

    // A list, nothing chosen for the user.
    let (status, page) = connect_page(&app, &path).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("<select name=tenant required"), "{page}");
    assert!(page.contains(r#"<option value="">Choose one</option>"#));
    assert!(page.contains(r#"<option value="acme">Site acme</option>"#));
    assert!(!page.contains("selected"));
    // Past the page without choosing, the list again.
    let (status, page) = connect_page(&app, &format!("{path}?proceed=1")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("<select name=tenant"));

    // Not a choice: refused, nothing goes to a server it names.
    let response = post_customer_app(&app, &path, "tenant=evil.example").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // A site: its admin's steps, with that site's settings page.
    let response = post_customer_app(&app, &path, "tenant=acme").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let page = String::from_utf8(body.to_vec()).unwrap();
    assert!(page.contains("https://acme.example/settings"), "{page}");
    assert!(page.contains("https://connect.example/v1/oauth/callback"));
    assert!(page.contains("?proceed=1"));

    // Then that site's consent.
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("{path}?proceed=1"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let authorization_url = response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(
        authorization_url.starts_with(&format!("{}/acme/authorize?", vendor.uri())),
        "{authorization_url}"
    );
    assert!(
        callback(&app, &state_of(&authorization_url), "")
            .await
            .contains("status=connected")
    );

    // Reconnecting offers the site it used.
    let next_path = new_connect_path(&app, &key).await;
    let (_, page) = connect_page(&app, &next_path).await;
    assert!(page.contains(r#"<option value="acme" selected>"#), "{page}");

    let gateway = || {
        app.clone().oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/user-a/mcp/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ACCEPT, "application/json, text/event-stream")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
                ))
                .unwrap(),
        )
    };
    assert_eq!(gateway().await.unwrap().status(), StatusCode::OK);
    // A connection from before the app asked has no site stored: its legacy one.
    #[expect(
        clippy::disallowed_methods,
        reason = "test setup: a connection from before the app asked for a tenant"
    )]
    sqlx::query("DELETE FROM connection_tenants")
        .execute(database.pool())
        .await
        .unwrap();
    assert_eq!(gateway().await.unwrap().status(), StatusCode::OK);
    vendor.verify().await;
}

// Was a bug: tenant lookup took a second pool connection while each refresh held its grant lock.
#[tokio::test]
async fn tenant_refreshes_more_grants_than_pool_connections() {
    let database = TestDatabase::new().await;
    let vendor = tenant_vendor_with_expiry("acme", 30, 4, 4, 0).await;
    let (app, repository, _) = fixture_from(
        database.pool().clone(),
        vec![tenant_app(&vendor)],
        HashMap::new(),
        "https://connect.example",
    );
    let mut keys = Vec::new();
    for _ in 0..4 {
        let key = repository
            .create_customer_with_origins("Macro", &["https://customer.example".into()])
            .await
            .unwrap();
        let response = app.clone().oneshot(Request::builder().method(Method::POST).uri("/v1/connect-sessions")
            .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"external_user_id":"user-a","app_id":"testapp","redirect_url":"https://customer.example/done"}).to_string())).unwrap()).await.unwrap();
        let body: Value =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        let path = Url::parse(body["connect_url"].as_str().unwrap())
            .unwrap()
            .path()
            .to_owned();
        let response = post_customer_app(&app, &path, "tenant=ACME").await;
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        let state = state_of(response.headers()[header::LOCATION].to_str().unwrap());
        assert!(
            callback(&app, &state, "")
                .await
                .contains("status=connected")
        );
        keys.push(key);
    }
    let exports = futures::future::join_all(keys.iter().map(|key| export(&app, key.as_str())));
    let results = tokio::time::timeout(std::time::Duration::from_secs(8), exports)
        .await
        .unwrap();
    for (status, body) in results {
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["accessToken"], "refreshed-tenant-token");
    }
    vendor.verify().await;
}

/// A tenant vendor that refuses Connect's own client, where each account's
/// admin makes a confidential client and an MCP connection with its own URL:
/// Zendesk's "Bring your own provider". Tokens last 30 seconds, so every use
/// refreshes.
async fn byo_vendor(tenant: &str, exchanges: u64, refreshes: u64, mcp_calls: u64) -> MockServer {
    let server = MockServer::start().await;
    let base = format!("{}/{tenant}", server.uri());
    Mock::given(method("GET"))
        .and(path(format!(
            "/.well-known/oauth-authorization-server/{tenant}/mcp/CONN1"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issuer": base,
            "authorization_endpoint": format!("{base}/authorize"),
            "token_endpoint": format!("{base}/token"),
            "client_id_metadata_document_supported": true,
            "token_endpoint_auth_methods_supported": ["none"],
            "response_types_supported": ["code"],
            "code_challenge_methods_supported": ["S256"]
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/{tenant}/token")))
        .and(body_string_contains("client_secret=s3cret"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "byo-token", "refresh_token": "byo-refresh",
            "token_type": "Bearer", "expires_in": 30
        })))
        .expect(exchanges)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/{tenant}/token")))
        .and(body_string_contains("client_secret=s3cret"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "refreshed-byo-token", "refresh_token": "next-byo-refresh",
            "token_type": "Bearer", "expires_in": 3600
        })))
        .expect(refreshes)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/{tenant}/mcp/CONN1")))
        .and(header_matcher(
            "authorization",
            "Bearer refreshed-byo-token",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "jsonrpc": "2.0", "id": 1, "result": {"tools": []}
        })))
        .expect(mcp_calls)
        .mount(&server)
        .await;
    server
}

fn byo_app(vendor: &MockServer) -> App {
    let mut app = tenant_app(vendor);
    app.tenant.as_mut().unwrap().byo = Some(connect_registry::Byo::Required);
    app.org_setup = Some(connect_registry::OrgSetup {
        summary: "A Test admin sets up a client and a connection.".into(),
        steps: vec!["Make a client.".into(), "Make a connection.".into()],
        settings_url: "https://vendor.example/help".into(),
        required: true,
        allowlist: Some(connect_registry::OrgAllowlist::Callback),
    });
    app
}

async fn connect_path_for(app: &axum::Router, key: &str, user: &str) -> String {
    let response = app.clone().oneshot(Request::builder().method(Method::POST).uri("/v1/connect-sessions")
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"external_user_id":user,"app_id":"testapp","redirect_url":"https://customer.example/done"}).to_string())).unwrap()).await.unwrap();
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    Url::parse(body["connect_url"].as_str().unwrap())
        .unwrap()
        .path()
        .to_owned()
}

async fn page_of(response: axum::response::Response) -> String {
    let body = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(body.to_vec()).unwrap()
}

fn client_id_of(response: &axum::response::Response) -> String {
    let url = Url::parse(response.headers()[header::LOCATION].to_str().unwrap()).unwrap();
    url.query_pairs()
        .find(|(key, _)| key == "client_id")
        .unwrap()
        .1
        .into_owned()
}

#[tokio::test]
async fn an_account_brings_its_own_client_and_connection_for_all_its_users() {
    let database = TestDatabase::new().await;
    let vendor = byo_vendor("acme", 2, 1, 1).await;
    let (app, repository, _) = fixture_from(
        database.pool().clone(),
        vec![byo_app(&vendor)],
        HashMap::new(),
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let connection = format!("{}/acme/mcp/CONN1", vendor.uri());
    let form = |connection: &str, client: &str| {
        let mut form = url::form_urlencoded::Serializer::new(String::new());
        form.append_pair("connection_url", connection)
            .append_pair("client_id", client)
            .append_pair("client_secret", "s3cret");
        form.finish()
    };

    // The account has no client: after the subdomain, the page asks its admin.
    let path = connect_path_for(&app, key.as_str(), "admin").await;
    let (_, page) = connect_page(&app, &path).await;
    assert!(page.contains("name=setup"), "{page}");
    let response = post_customer_app(&app, &path, "tenant=acme").await;
    assert_eq!(response.status(), StatusCode::OK);
    let page = page_of(response).await;
    assert!(page.contains("name=connection_url"), "{page}");
    assert!(page.contains("Make a connection."));
    assert!(page.contains("https://connect.example/v1/oauth/callback"));

    // Only a connection on that account's own MCP address passes: the user's
    // token is sent wherever this says.
    for bad in [
        "https://evil.example/acme/mcp/CONN1".to_owned(),
        format!("{}/other/mcp/CONN1", vendor.uri()),
        format!("{}/acme/mcp", vendor.uri()),
        format!("{}/acme/mcp/CONN1/../../x", vendor.uri()),
        format!("{}/acme/mcp/CONN1?to=evil", vendor.uri()),
    ] {
        let response = post_customer_app(&app, &path, &form(&bad, "acme_client")).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{bad}");
        let page = page_of(response).await;
        assert!(page.contains("That didn't look right"), "{page}");
        assert!(!page.contains("s3cret"));
    }

    // The admin's own consent goes through the account's client and proves it.
    let response = post_customer_app(&app, &path, &form(&connection, "acme_client")).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(
        response.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .starts_with(&format!("{}/acme/authorize?", vendor.uri()))
    );
    assert_eq!(client_id_of(&response), "acme_client");
    let state = state_of(response.headers()[header::LOCATION].to_str().unwrap());
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );

    // The gateway refreshes with the client's secret and forwards to the
    // connection's own URL.
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/admin/mcp/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ACCEPT, "application/json, text/event-stream")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // Someone who can't finish a consent can't replace the account's client.
    let squat = connect_path_for(&app, key.as_str(), "squatter").await;
    let response = post_customer_app(&app, &squat, "tenant=acme&setup=1").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(page_of(response).await.contains("<code>acme_client</code>"));
    Mock::given(method("GET"))
        .and(wiremock::matchers::path(
            "/.well-known/oauth-authorization-server/acme/mcp/CONN2",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issuer": format!("{}/acme", vendor.uri()),
            "authorization_endpoint": format!("{}/acme/authorize", vendor.uri()),
            "token_endpoint": format!("{}/acme/token", vendor.uri()),
            "response_types_supported": ["code"],
            "code_challenge_methods_supported": ["S256"]
        })))
        .mount(&vendor)
        .await;
    let other = format!("{}/acme/mcp/CONN2", vendor.uri());
    let response = post_customer_app(&app, &squat, &form(&other, "squat_client")).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(client_id_of(&response), "squat_client");

    // Everyone else on the account connects with the subdomain alone.
    let path = connect_path_for(&app, key.as_str(), "agent").await;
    let response = post_customer_app(&app, &path, "tenant=acme").await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(client_id_of(&response), "acme_client");
    let state = state_of(response.headers()[header::LOCATION].to_str().unwrap());
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );

    // Another customer's users don't get this customer's client.
    let stranger = repository
        .create_customer_with_origins("Other", &["https://customer.example".into()])
        .await
        .unwrap();
    let path = connect_path_for(&app, stranger.as_str(), "user-a").await;
    let response = post_customer_app(&app, &path, "tenant=acme").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(page_of(response).await.contains("name=connection_url"));
    vendor.verify().await;
}

#[tokio::test]
async fn an_optional_own_client_leaves_connects_own_client_the_default() {
    let database = TestDatabase::new().await;
    let vendor = tenant_vendor_with_expiry("acme", 3600, 1, 0, 0).await;
    let mut optional = byo_app(&vendor);
    optional.tenant.as_mut().unwrap().byo = Some(connect_registry::Byo::Optional);
    let (app, repository, _) = fixture_from(
        database.pool().clone(),
        vec![optional],
        HashMap::new(),
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    // With nothing stored, the subdomain goes straight to Connect's CIMD client.
    let path = connect_path_for(&app, key.as_str(), "user-a").await;
    let response = post_customer_app(&app, &path, "tenant=acme").await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        client_id_of(&response),
        "https://connect.example/v1/oauth/client-metadata.json"
    );
    let state = state_of(response.headers()[header::LOCATION].to_str().unwrap());
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    // An admin can still ask for the form.
    let path = connect_path_for(&app, key.as_str(), "admin").await;
    let response = post_customer_app(&app, &path, "tenant=acme&setup=1").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(page_of(response).await.contains("name=connection_url"));
    vendor.verify().await;
}

async fn put_company_client(
    app: &axum::Router,
    key: &str,
    client_id: &str,
    client_secret: &str,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/v1/account/clients/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"client_id": client_id, "client_secret": client_secret}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    (status, body)
}

async fn authorize_company_user(app: &axum::Router, key: &str, user: &str) -> String {
    let path = connect_path_for(app, key, user).await;
    let response = app
        .clone()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned()
}

fn request_has_client(request: &wiremock::Request, client_id: &str, secret: &str) -> bool {
    let basic = format!("Basic {}", STANDARD.encode(format!("{client_id}:{secret}")));
    request
        .headers
        .get(header::AUTHORIZATION)
        .is_some_and(|value| value.as_bytes() == basic.as_bytes())
        || String::from_utf8_lossy(&request.body).contains(&format!("client_secret={secret}"))
}

#[tokio::test]
async fn a_customer_registers_its_own_client_and_its_users_grants_use_it() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    let basic = format!("Basic {}", STANDARD.encode("company-client:company-secret"));
    for grant_type in ["authorization_code", "refresh_token"] {
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(header_matcher("authorization", basic.as_str()))
            .and(body_string_contains(grant_type))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "customer-token", "refresh_token": "customer-refresh",
                "token_type": "Bearer", "expires_in": 30, "scope": "read"
            })))
            .with_priority(1)
            .expect(1)
            .mount(&vendor)
            .await;
    }
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = customer(&repository).await;
    let (status, registered) =
        put_company_client(&app, key.as_str(), "company-client", "company-secret").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(registered["client_id"], "company-client");
    assert_eq!(
        registered["redirect_uri"],
        "https://connect.example/v1/oauth/callback"
    );
    let url = authorize_company_user(&app, key.as_str(), "user-a").await;
    assert_eq!(
        Url::parse(&url)
            .unwrap()
            .query_pairs()
            .find(|(k, _)| k == "client_id")
            .unwrap()
            .1,
        "company-client"
    );
    assert!(
        callback(&app, &state_of(&url), "")
            .await
            .contains("status=connected")
    );
    assert_eq!(export(&app, key.as_str()).await.0, StatusCode::OK);

    let other = customer(&repository).await;
    let url = authorize_company_user(&app, other.as_str(), "user-a").await;
    assert_eq!(
        Url::parse(&url)
            .unwrap()
            .query_pairs()
            .find(|(k, _)| k == "client_id")
            .unwrap()
            .1,
        "own-client"
    );

    let requests = vendor.received_requests().await.unwrap();
    for grant_type in ["authorization_code", "refresh_token"] {
        assert!(requests.iter().any(|request| {
            request.url.path() == "/token"
                && String::from_utf8_lossy(&request.body)
                    .contains(&format!("grant_type={grant_type}"))
                && request_has_client(request, "company-client", "company-secret")
        }));
    }
    vendor.verify().await;
}

#[tokio::test]
async fn replacing_a_customer_client_keeps_old_grants_refreshing() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    for (client, grant_type) in [
        ("old-client:old-secret", "authorization_code"),
        ("new-client:new-secret", "authorization_code"),
        ("old-client:old-secret", "refresh_token"),
    ] {
        let basic = format!("Basic {}", STANDARD.encode(client));
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(header_matcher("authorization", basic.as_str()))
            .and(body_string_contains(grant_type))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "customer-token", "refresh_token": "customer-refresh",
                "token_type": "Bearer", "expires_in": 30, "scope": "read"
            })))
            .with_priority(1)
            .expect(1)
            .mount(&vendor)
            .await;
    }
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = customer(&repository).await;
    assert_eq!(
        put_company_client(&app, key.as_str(), "old-client", "old-secret")
            .await
            .0,
        StatusCode::OK
    );
    let old = authorize_company_user(&app, key.as_str(), "user-a").await;
    assert!(
        callback(&app, &state_of(&old), "")
            .await
            .contains("status=connected")
    );
    assert_eq!(
        put_company_client(&app, key.as_str(), "new-client", "new-secret")
            .await
            .0,
        StatusCode::OK
    );
    let new = authorize_company_user(&app, key.as_str(), "user-b").await;
    assert_eq!(
        Url::parse(&new)
            .unwrap()
            .query_pairs()
            .find(|(k, _)| k == "client_id")
            .unwrap()
            .1,
        "new-client"
    );
    assert!(
        callback(&app, &state_of(&new), "")
            .await
            .contains("status=connected")
    );
    assert_eq!(export(&app, key.as_str()).await.0, StatusCode::OK);
    let requests = vendor.received_requests().await.unwrap();
    assert!(requests.iter().any(|request| request.url.path() == "/token"
        && String::from_utf8_lossy(&request.body).contains("grant_type=refresh_token")
        && request_has_client(request, "old-client", "old-secret")));
    assert!(requests.iter().any(|request| request.url.path() == "/token"
        && String::from_utf8_lossy(&request.body).contains("grant_type=authorization_code")
        && request_has_client(request, "new-client", "new-secret")));
    vendor.verify().await;
}

#[tokio::test]
async fn a_vendor_rejected_customer_client_needs_reauth() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    let basic = format!("Basic {}", STANDARD.encode("company-client:company-secret"));
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(header_matcher("authorization", basic.as_str()))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error":"invalid_client"})))
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = customer(&repository).await;
    assert_eq!(
        put_company_client(&app, key.as_str(), "company-client", "company-secret")
            .await
            .0,
        StatusCode::OK
    );
    let url = authorize_company_user(&app, key.as_str(), "user-a").await;
    assert!(
        callback(&app, &state_of(&url), "")
            .await
            .contains("status=connected")
    );
    let (status, body) = export(&app, key.as_str()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "needs_reauth");
    vendor.verify().await;
}

#[tokio::test]
async fn deleting_a_customer_client_returns_new_consents_to_connects_client() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = customer(&repository).await;
    assert_eq!(
        put_company_client(&app, key.as_str(), "company-client", "company-secret")
            .await
            .0,
        StatusCode::OK
    );
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/v1/account/clients/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let url = authorize_company_user(&app, key.as_str(), "user-a").await;
    assert_eq!(
        Url::parse(&url)
            .unwrap()
            .query_pairs()
            .find(|(k, _)| k == "client_id")
            .unwrap()
            .1,
        "own-client"
    );
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn self_serve_customers_need_their_own_client_for_connect_owned_apps() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = customer(&repository).await;
    let customer_id = repository.authenticate(key.as_str()).await.unwrap();
    // A self-serve customer that proved its email: the gate is tested in signup.
    sqlx::query("UPDATE customers SET self_serve = true, email_verified_at = now() WHERE id = $1")
        .bind(customer_id)
        .execute(database.pool())
        .await
        .unwrap();

    let session = || {
        Request::builder().method(Method::POST).uri("/v1/connect-sessions")
        .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"external_user_id":"user-a","app_id":"testapp","redirect_url":"https://customer.example/done"}).to_string())).unwrap()
    };
    let response = app.clone().oneshot(session()).await.unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["error"], "own_client_required");

    for kind in [ClientRegistration::Dcr, ClientRegistration::Cimd] {
        let (open_app, _, _) = fixture(
            database.pool().clone(),
            &vendor,
            kind,
            "https://connect.example",
        );
        assert_eq!(
            open_app.oneshot(session()).await.unwrap().status(),
            StatusCode::OK
        );
    }
    assert_eq!(
        put_company_client(&app, key.as_str(), "company-client", "company-secret")
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        app.oneshot(session()).await.unwrap().status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn customer_client_signs_api_connector_consent_and_token_export() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let basic = format!("Basic {}", STANDARD.encode("company-client:company-secret"));
    Mock::given(method("POST"))
        .and(path("/api/token"))
        .and(header_matcher("authorization", basic.as_str()))
        .and(body_string_contains("authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "api-token", "refresh_token": "api-refresh",
            "token_type": "bearer", "expires_in": 3600
        })))
        .expect(1)
        .mount(&vendor)
        .await;
    let connector = App {
        id: AppId::parse("testapp").unwrap(),
        name: "Test API".into(),
        description: "Test API connector".into(),
        access: vec![Access::Mcp, Access::Api],
        connector: connect_registry::Connector::Api,
        mcp_url: String::new(),
        client_registration: ClientRegistration::OwnApp,
        customer_app: false,
        scopes: vec!["read".into()],
        authorize_params: std::collections::BTreeMap::new(),
        revocation_url: None,
        revocation: Revocation::Token,
        revokes: None,
        consent_revokes: None,
        api: Some(api_oauth(&vendor, true)),
        api_key: None,
        org_setup: None,
        tenant: None,
        superseded_by: None,
        pipedream_app_slugs: vec![],
        status: Status::Live,
        probed: NaiveDate::from_ymd_opt(2026, 11, 12).unwrap(),
        icon_svg: None,
        refresh_token_expires_in: None,
    };
    let own_apps = HashMap::from([(
        "testapp".into(),
        Client {
            id: "own-client".into(),
            secret: Some("own-secret".to_owned().into()),
            kind: ClientRegistration::OwnApp,
        },
    )]);
    let (app, repository, _) = fixture_from(
        database.pool().clone(),
        vec![connector],
        own_apps,
        "https://connect.example",
    );
    let key = customer(&repository).await;
    assert_eq!(
        put_company_client(&app, key.as_str(), "company-client", "company-secret")
            .await
            .0,
        StatusCode::OK
    );
    let url = authorize_company_user(&app, key.as_str(), "user-a").await;
    assert_eq!(
        Url::parse(&url)
            .unwrap()
            .query_pairs()
            .find(|(k, _)| k == "client_id")
            .unwrap()
            .1,
        "company-client"
    );
    assert!(
        callback(&app, &state_of(&url), "")
            .await
            .contains("status=connected")
    );
    let (status, body) = export(&app, key.as_str()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["accessToken"], "api-token");
    vendor.verify().await;
}

#[tokio::test]
async fn customer_client_list_hides_secrets_and_rejects_byo_apps() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, repository, _) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = customer(&repository).await;
    assert_eq!(
        put_company_client(&app, key.as_str(), "company-client", "company-secret")
            .await
            .0,
        StatusCode::OK
    );
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/account/clients")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert!(!String::from_utf8_lossy(&bytes).contains("company-secret"));
    let listed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["client_id"], "company-client");
    assert_eq!(
        listed[0]["redirect_uri"],
        "https://connect.example/v1/oauth/callback"
    );
    assert_eq!(
        put_company_client(&app, key.as_str(), " ", "company-secret")
            .await
            .1["error"],
        "invalid_client"
    );

    let (byo, _, _) = fixture_from(
        database.pool().clone(),
        vec![byo_app(&vendor)],
        HashMap::new(),
        "https://connect.example",
    );
    let (status, body) =
        put_company_client(&byo, key.as_str(), "company-client", "company-secret").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "client_not_supported");
}

/// What a [`SlackHome`](connect_core::domain::ports::SlackHome) was told, in order.
#[derive(Debug, PartialEq)]
enum HomeEvent {
    Connected(uuid::Uuid, String),
    /// Customer, the bot's connection, team, Slack user and token, and
    /// whether its connection still existed when the Home was told.
    Disconnecting(uuid::Uuid, uuid::Uuid, String, String, String, bool),
}

#[derive(Default)]
struct RecordingHome {
    events: std::sync::Mutex<Vec<HomeEvent>>,
    pool: std::sync::OnceLock<sqlx::PgPool>,
}

impl RecordingHome {
    fn events(&self) -> std::sync::MutexGuard<'_, Vec<HomeEvent>> {
        self.events.lock().unwrap()
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
#[async_trait::async_trait]
impl connect_core::domain::ports::SlackHome for RecordingHome {
    fn connected(&self, customer_id: uuid::Uuid, user_id: String) {
        self.events()
            .push(HomeEvent::Connected(customer_id, user_id));
    }

    async fn disconnecting(
        &self,
        customer_id: uuid::Uuid,
        bot: &connect_core::domain::ports::SlackBot,
    ) {
        let pool = self.pool.get().expect("the fixture sets the pool");
        let connected: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM connections WHERE id = $1)")
                .bind(bot.connection_id)
                .fetch_one(pool)
                .await
                .unwrap();
        self.events().push(HomeEvent::Disconnecting(
            customer_id,
            bot.connection_id,
            bot.team_id.clone(),
            bot.slack_user_id.clone(),
            bot.token.to_string(),
            connected,
        ));
    }
}

struct SlackFixture {
    app: axum::Router,
    repository: Arc<PostgresRepository>,
    oauth: Arc<OAuthService>,
    cipher: Arc<dyn GrantCipher>,
    home: Arc<RecordingHome>,
}

/// Connect's Slack connector against a mock Slack, answering the way
/// `oauth.v2.access` does.
fn slack_fixture(pool: sqlx::PgPool, vendor: &MockServer) -> SlackFixture {
    let app = App {
        id: AppId::parse("slack").unwrap(),
        name: "Slack".into(),
        description: "Slack".into(),
        access: vec![Access::Mcp, Access::Api],
        connector: connect_registry::Connector::Api,
        mcp_url: String::new(),
        client_registration: ClientRegistration::OwnApp,
        customer_app: false,
        scopes: vec!["search:read".into(), "chat:write".into()],
        authorize_params: Default::default(),
        revocation_url: None,
        revocation: Revocation::Token,
        revokes: None,
        consent_revokes: None,
        api: Some(ApiOAuth {
            authorization_url: format!("{}/oauth/v2/authorize", vendor.uri()),
            token_url: format!("{}/api/oauth.v2.access", vendor.uri()),
            scopes: vec!["search:read".into(), "chat:write".into()],
            scope_separator: ",".into(),
            scope_param: "user_scope".into(),
            authorize_params: std::collections::BTreeMap::from([(
                "scope".into(),
                "team:read".into(),
            )]),
            token_request: ApiTokenRequest::FormPost,
            token_response: connect_registry::ApiTokenResponse::SlackV2,
            legacy_scopes: Default::default(),
            serves_mcp: true,
            revocation_url: None,
            revocation: Revocation::Token,
            revokes: None,
        }),
        api_key: None,
        org_setup: None,
        tenant: None,
        superseded_by: None,
        pipedream_app_slugs: vec![],
        status: Status::Live,
        probed: NaiveDate::from_ymd_opt(2026, 11, 13).unwrap(),
        icon_svg: None,
        refresh_token_expires_in: None,
    };
    let apps: &'static [App] = Box::leak(vec![app].into_boxed_slice());
    let own_apps = HashMap::from([(
        "slack".into(),
        Client {
            id: "own-client".into(),
            secret: Some("own-secret".to_owned().into()),
            kind: ClientRegistration::OwnApp,
        },
    )]);
    let home = Arc::new(RecordingHome::default());
    home.pool.set(pool.clone()).unwrap();
    let repository = Arc::new(PostgresRepository::new(pool));
    let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
    )));
    let oauth = Arc::new(
        OAuthService::new(
            repository.clone(),
            cipher.clone(),
            Arc::new(VendorOAuth::new().unwrap()),
            apps,
            Url::parse("https://connect.example").unwrap(),
            own_apps,
        )
        .with_slack_home(home.clone()),
    );
    let router = router(Components::new(apps, repository.clone(), oauth.clone()).unwrap());
    SlackFixture {
        app: router,
        repository,
        oauth,
        cipher,
        home,
    }
}

/// Slack's answer to a combined install; `bot` false is an install whose app
/// has no bot (a customer's own Slack app).
async fn mount_slack_token(vendor: &MockServer, bot: bool, times: u64) {
    let mut body = json!({
        "ok": true,
        "app_id": "A0MOCK",
        "authed_user": {
            "id": "U0MOCKUSER",
            "scope": "search:read,chat:write",
            "access_token": "xoxp-user",
            "token_type": "user"
        },
        "enterprise": null,
        "is_enterprise_install": false
    });
    if bot {
        let fields = body.as_object_mut().unwrap();
        fields.insert("scope".into(), json!("team:read"));
        fields.insert("token_type".into(), json!("bot"));
        fields.insert("access_token".into(), json!("xoxb-bot"));
        fields.insert("bot_user_id".into(), json!("U0MOCKBOT"));
        fields.insert("team".into(), json!({"id": "T0MOCKTEAM", "name": "Mock"}));
    }
    Mock::given(method("POST"))
        .and(path("/api/oauth.v2.access"))
        .and(body_string_contains("client_secret=own-secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .expect(times)
        .mount(vendor)
        .await;
}

/// The vendor URL a new connect session for `app_id` sends the user to.
async fn authorization_url(app: &axum::Router, key: &str, user: &str, app_id: &str) -> String {
    let response = app.clone().oneshot(Request::builder().method(Method::POST).uri("/v1/connect-sessions")
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"external_user_id":user,"app_id":app_id,"redirect_url":"https://customer.example/done"}).to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let path = Url::parse(body["connect_url"].as_str().unwrap())
        .unwrap()
        .path()
        .to_owned();
    let response = app
        .clone()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned()
}

async fn slack_export(app: &axum::Router, key: &str) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/users/user-a/connections/slack/token")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    (status, body)
}

#[tokio::test]
async fn slack_asks_for_user_scopes_apart_from_its_bots() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    let slack = slack_fixture(database.pool().clone(), &vendor);
    let key = customer(&slack.repository).await;
    let url = authorization_url(&slack.app, key.as_str(), "user-a", "slack").await;
    assert!(
        url.starts_with(&format!("{}/oauth/v2/authorize?", vendor.uri())),
        "{url}"
    );
    let pairs: Vec<(String, String)> = Url::parse(&url)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect();
    let values = |name: &str| {
        pairs
            .iter()
            .filter(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(values("user_scope"), ["search:read,chat:write"]);
    assert_eq!(values("scope"), ["team:read"]);
    assert_eq!(values("client_id"), ["own-client"]);
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "test reads its isolated database"
)]
async fn slacks_install_stores_the_bot_beside_the_users_grant_until_disconnect() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    mount_slack_token(&vendor, true, 1).await;
    let slack = slack_fixture(database.pool().clone(), &vendor);
    let key = customer(&slack.repository).await;
    let customer_id = slack.repository.authenticate(key.as_str()).await.unwrap();
    let url = authorization_url(&slack.app, key.as_str(), "user-a", "slack").await;
    let done = callback(&slack.app, &state_of(&url), "").await;
    assert!(done.contains("status=connected"), "{done}");

    // The connection's grant is the user's token, never the bot's.
    let (status, body) = slack_export(&slack.app, key.as_str()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "xoxp-user");

    let bot = slack
        .oauth
        .slack_bot(customer_id, "user-a")
        .await
        .unwrap()
        .expect("the install's bot is stored");
    assert_eq!(bot.team_id, "T0MOCKTEAM");
    assert_eq!(bot.slack_user_id, "U0MOCKUSER");
    assert_eq!(bot.token.as_str(), "xoxb-bot");
    assert!(
        slack
            .oauth
            .slack_bot(customer_id, "user-b")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        *slack.home.events(),
        [HomeEvent::Connected(customer_id, "user-a".into())]
    );

    // Sealed under its own context: the bot's envelope never opens as the
    // connection's grant.
    let row: (Vec<u8>, Vec<u8>, Vec<u8>, String, i16) = sqlx::query_as(
        "SELECT ciphertext, nonce, encrypted_data_key, kms_key_id, encryption_version FROM slack_bots WHERE connection_id = $1",
    )
    .bind(bot.connection_id)
    .fetch_one(database.pool())
    .await
    .unwrap();
    let envelope = connect_connections::domain::Envelope {
        ciphertext: row.0,
        nonce: row.1,
        encrypted_data_key: row.2,
        kms_key_id: row.3,
        encryption_version: row.4,
        access_token_expires_at: None,
        refresh_by: None,
    };
    assert!(
        slack
            .cipher
            .open(customer_id, bot.connection_id, &envelope)
            .await
            .is_err()
    );

    let (status, _) = disconnect(&slack.app, key.as_str(), "user-a", "slack").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        slack.home.events()[1..],
        // Told while the connection still exists: the bot's token is never
        // used after its connection is gone (privacy policy, token use).
        [HomeEvent::Disconnecting(
            customer_id,
            bot.connection_id,
            "T0MOCKTEAM".into(),
            "U0MOCKUSER".into(),
            "xoxb-bot".into(),
            true,
        )]
    );
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM slack_bots")
        .fetch_one(database.pool())
        .await
        .unwrap();
    assert_eq!(rows, 0);
    assert!(
        slack
            .oauth
            .slack_bot(customer_id, "user-a")
            .await
            .unwrap()
            .is_none()
    );
    vendor.verify().await;
}

#[tokio::test]
async fn a_slack_consent_without_a_bot_clears_the_older_one() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    mount_slack_token(&vendor, true, 1).await;
    let slack = slack_fixture(database.pool().clone(), &vendor);
    let key = customer(&slack.repository).await;
    let customer_id = slack.repository.authenticate(key.as_str()).await.unwrap();
    let url = authorization_url(&slack.app, key.as_str(), "user-a", "slack").await;
    assert!(
        callback(&slack.app, &state_of(&url), "")
            .await
            .contains("status=connected")
    );
    let first = slack.oauth.slack_bot(customer_id, "user-a").await.unwrap();
    let connection_id = first.expect("stored").connection_id;
    vendor.verify().await;

    vendor.reset().await;
    mount_slack_token(&vendor, false, 1).await;
    let url = authorization_url(&slack.app, key.as_str(), "user-a", "slack").await;
    assert!(
        callback(&slack.app, &state_of(&url), "")
            .await
            .contains("status=connected")
    );
    assert!(
        slack
            .oauth
            .slack_bot(customer_id, "user-a")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        slack_export(&slack.app, key.as_str()).await.1["accessToken"],
        "xoxp-user"
    );
    // Only the consent that stored a bot told the App Home.
    assert_eq!(slack.home.events().len(), 1);

    // forget_slack_bot drops a bot Slack reports dead.
    vendor.reset().await;
    mount_slack_token(&vendor, true, 1).await;
    let url = authorization_url(&slack.app, key.as_str(), "user-a", "slack").await;
    callback(&slack.app, &state_of(&url), "").await;
    assert!(
        slack
            .oauth
            .slack_bot(customer_id, "user-a")
            .await
            .unwrap()
            .is_some()
    );
    slack.oauth.forget_slack_bot(connection_id).await.unwrap();
    assert!(
        slack
            .oauth
            .slack_bot(customer_id, "user-a")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        slack_export(&slack.app, key.as_str()).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_failed_slack_install_stores_nothing() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    let slack = slack_fixture(database.pool().clone(), &vendor);
    let key = customer(&slack.repository).await;
    let customer_id = slack.repository.authenticate(key.as_str()).await.unwrap();
    for answer in [
        json!({"ok": false, "error": "invalid_code"}),
        // The bot alone: no user grant to connect with.
        json!({"ok": true, "token_type": "bot", "access_token": "xoxb-bot", "team": {"id": "T0MOCKTEAM"}}),
    ] {
        vendor.reset().await;
        Mock::given(method("POST"))
            .and(path("/api/oauth.v2.access"))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer))
            .expect(1)
            .mount(&vendor)
            .await;
        let url = authorization_url(&slack.app, key.as_str(), "user-a", "slack").await;
        let done = callback(&slack.app, &state_of(&url), "").await;
        assert!(done.contains("reason=exchange_failed"), "{done}");
        vendor.verify().await;
    }
    assert!(
        connected_apps(&slack.app, key.as_str(), "user-a")
            .await
            .is_empty()
    );
    assert!(
        slack
            .oauth
            .slack_bot(customer_id, "user-a")
            .await
            .unwrap()
            .is_none()
    );
    assert!(slack.home.events().is_empty());
}

#[tokio::test]
async fn json_basic_revocation_posts_the_access_token_with_the_clients_basic_auth() {
    let (revoked, requests) = disconnect_revoking(
        ClientRegistration::OwnApp,
        Revocation::JsonBasic,
        "/v1/oauth/revoke",
        ResponseTemplate::new(200).set_body_json(json!({})),
    )
    .await;
    assert_eq!(revoked, true);
    let request = &requests[0];
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(
        header_of(request, "authorization"),
        Some(format!("Basic {}", STANDARD.encode("shared:own-secret")).as_str())
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&request.body).unwrap(),
        json!({"token": "first-token"})
    );
    assert_eq!(request.url.query(), None);
}

/// Notion's shape: the MCP consent, then the API's own, whose OAuth server
/// revokes elsewhere. The API grant is revoked at the API's endpoint, as its
/// own client.
#[tokio::test]
async fn an_api_flows_grant_revokes_at_the_apis_own_endpoint() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    mount_api_token(&vendor, "api-token", 3600, 1).await;
    Mock::given(method("POST"))
        .and(path("/api/revoke"))
        .and(header_matcher("authorization", OWN_CLIENT_BASIC))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(1)
        .mount(&vendor)
        .await;
    let api = ApiOAuth {
        revocation_url: Some(format!("{}/api/revoke", vendor.uri())),
        revocation: Revocation::JsonBasic,
        ..api_oauth(&vendor, false)
    };
    let (app, repository, _) = fixture_with_api(
        database.pool().clone(),
        &vendor,
        ClientRegistration::Cimd,
        "https://connect.example",
        Some(api),
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    let next = callback(&app, &state, "").await;
    let done = callback(&app, &state_of(&next), "").await;
    assert!(done.contains("status=connected"), "{done}");

    let (status, body) = disconnect(&app, key.as_str(), "user-a", "testapp").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vendorGrantRevoked"], true);
    vendor.verify().await;
    let revoked = vendor
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.url.path() == "/api/revoke")
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&revoked.body).unwrap(),
        json!({"token": "api-token"})
    );
}

// ---------------------------------------------------------------------------
// A vendor's blip at its token, registration or revocation endpoint is tried
// again; a refusal is tried once.
// ---------------------------------------------------------------------------

/// A vendor's MCP server and authorization server metadata, with `extra`
/// fields; its endpoints are left for each test to mount.
async fn bare_vendor(extra: Value) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/mcp"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let mut metadata = json!({
        "issuer": server.uri(),
        "authorization_endpoint": format!("{}/authorize", server.uri()),
        "token_endpoint": format!("{}/token", server.uri()),
        "registration_endpoint": format!("{}/register", server.uri()),
        "response_types_supported": ["code"],
        "code_challenge_methods_supported": ["S256"]
    });
    if let (Some(metadata), Value::Object(extra)) = (metadata.as_object_mut(), extra) {
        metadata.extend(extra);
    }
    Mock::given(method("GET"))
        .and(path("/.well-known/oauth-authorization-server/mcp"))
        .respond_with(ResponseTemplate::new(200).set_body_json(metadata))
        .mount(&server)
        .await;
    server
}

/// Answers `path` with `status` for the first `failures` requests (all of
/// them when `None`), then with `then`.
async fn failing_then(
    vendor: &MockServer,
    endpoint: &str,
    status: u16,
    failures: Option<u64>,
    then: ResponseTemplate,
) {
    let failing = Mock::given(method("POST"))
        .and(path(endpoint))
        .respond_with(
            ResponseTemplate::new(status).set_body_json(json!({"error": "invalid_grant"})),
        )
        .with_priority(1);
    match failures {
        Some(times) => failing.up_to_n_times(times).mount(vendor).await,
        None => failing.mount(vendor).await,
    }
    Mock::given(method("POST"))
        .and(path(endpoint))
        .respond_with(then)
        .mount(vendor)
        .await;
}

async fn requests_to_endpoint(vendor: &MockServer, endpoint: &str) -> usize {
    vendor
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.url.path() == endpoint)
        .count()
}

fn own_client() -> Client {
    Client {
        id: "own-client".into(),
        secret: Some(zeroize::Zeroizing::new("own-secret".into())),
        kind: ClientRegistration::OwnApp,
    }
}

fn token_answer() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "access_token": "first-token", "refresh_token": "refresh-secret",
        "token_type": "Bearer", "expires_in": 3600
    }))
}

/// `(vendor status, failures before it answers, succeeds, requests)`: a blip
/// then an answer, a vendor down for every try, and a refusal.
const RETRY_CASES: [(u16, Option<u64>, bool, usize); 4] = [
    (503, Some(1), true, 2),
    (429, Some(2), true, 3),
    (503, None, false, 3),
    (400, None, false, 1),
];

#[tokio::test]
async fn exchange_tries_a_vendor_failure_again_and_a_refusal_once() {
    use connect_connections::domain::oauth::OAuthProvider as _;
    for (status, failures, succeeds, requests) in RETRY_CASES {
        let vendor = bare_vendor(json!({})).await;
        failing_then(&vendor, "/token", status, failures, token_answer()).await;
        let exchanged = VendorOAuth::new()
            .unwrap()
            .exchange(
                &format!("{}/mcp", vendor.uri()),
                "https://connect.example/v1/oauth/callback",
                &own_client(),
                "verifier",
                "code",
                &[],
            )
            .await;
        assert_eq!(exchanged.is_ok(), succeeds, "{status} {failures:?}");
        assert_eq!(
            requests_to_endpoint(&vendor, "/token").await,
            requests,
            "{status} {failures:?}"
        );
    }
}

#[tokio::test]
async fn api_exchange_tries_a_vendor_failure_again_and_a_refusal_once() {
    use connect_connections::domain::oauth::OAuthProvider as _;
    for (status, failures, succeeds, requests) in RETRY_CASES {
        let vendor = MockServer::start().await;
        failing_then(&vendor, "/api/token", status, failures, token_answer()).await;
        let exchanged = VendorOAuth::new()
            .unwrap()
            .api_exchange(
                &api_oauth(&vendor, false),
                "https://connect.example/v1/oauth/callback",
                &own_client(),
                "code",
            )
            .await;
        assert_eq!(exchanged.is_ok(), succeeds, "{status} {failures:?}");
        assert_eq!(
            requests_to_endpoint(&vendor, "/api/token").await,
            requests,
            "{status} {failures:?}"
        );
    }
}

#[tokio::test]
async fn registration_tries_a_vendor_failure_again_and_a_refusal_once() {
    use connect_connections::domain::oauth::OAuthProvider as _;
    // A public client through rmcp, and a confidential one through Connect's
    // own request (Supabase lists no `none`).
    for extra in [
        json!({}),
        json!({"token_endpoint_auth_methods_supported": ["client_secret_basic"]}),
    ] {
        for (status, failures, succeeds, requests) in RETRY_CASES {
            let vendor = bare_vendor(extra.clone()).await;
            let registered = ResponseTemplate::new(201).set_body_json(json!({
                "client_id": "dynamic-client", "client_secret": "dynamic-secret",
                "redirect_uris": ["https://connect.example/v1/oauth/callback"]
            }));
            failing_then(&vendor, "/register", status, failures, registered).await;
            let client = VendorOAuth::new()
                .unwrap()
                .register(
                    &format!("{}/mcp", vendor.uri()),
                    "https://connect.example/v1/oauth/callback",
                    &[],
                )
                .await;
            assert_eq!(
                client.as_ref().map(|client| client.id.as_str()).ok(),
                succeeds.then_some("dynamic-client"),
                "{extra} {status} {failures:?}"
            );
            assert_eq!(
                requests_to_endpoint(&vendor, "/register").await,
                requests,
                "{extra} {status} {failures:?}"
            );
        }
    }
}

#[tokio::test]
async fn revocation_tries_a_vendor_failure_again_and_a_refusal_once() {
    use connect_connections::domain::oauth::{OAuthProvider as _, RevokeError};
    use connect_core::domain::Grant;
    let grant = Grant {
        access_token: "first-token".into(),
        refresh_token: Some("refresh-secret".into()),
        token_type: "Bearer".into(),
        expires_at: None,
        scopes: vec![],
        refresh_by: None,
    };
    for (status, failures, succeeds, requests) in RETRY_CASES {
        let vendor = MockServer::start().await;
        failing_then(
            &vendor,
            "/revoke",
            status,
            failures,
            ResponseTemplate::new(200),
        )
        .await;
        let revoked = VendorOAuth::new()
            .unwrap()
            .revoke(
                Revocation::Token,
                &format!("{}/revoke", vendor.uri()),
                &grant,
                None,
            )
            .await;
        match revoked {
            Ok(()) => assert!(succeeds, "{status} {failures:?}"),
            Err(RevokeError::Rejected(rejected)) => {
                assert!(!succeeds && rejected == status, "{status} {failures:?}")
            }
            Err(error) => panic!("{status} {failures:?}: {error}"),
        }
        assert_eq!(
            requests_to_endpoint(&vendor, "/revoke").await,
            requests,
            "{status} {failures:?}"
        );
    }

    // Slack's ok:false is an answer: tried once.
    let vendor = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/revoke"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": false})))
        .expect(1)
        .mount(&vendor)
        .await;
    let revoked = VendorOAuth::new()
        .unwrap()
        .revoke(
            Revocation::Slack,
            &format!("{}/revoke", vendor.uri()),
            &grant,
            None,
        )
        .await;
    assert!(matches!(revoked, Err(RevokeError::Declined)), "{revoked:?}");
}

/// A key the test vendor's API takes.
const PASTED_KEY: &str = "grn_pasted-key-1";

/// An app like Granola: the vendor's MCP over OAuth, and its API by a key the
/// user creates, checked at the vendor's `/v1/notes`.
fn api_key_app(vendor: &MockServer) -> App {
    App {
        id: AppId::parse("testapp").unwrap(),
        name: "Test".into(),
        description: "Test MCP".into(),
        access: vec![Access::Mcp, Access::Api],
        connector: connect_registry::Connector::VendorMcp,
        mcp_url: format!("{}/mcp", vendor.uri()),
        client_registration: ClientRegistration::Cimd,
        customer_app: false,
        scopes: vec!["read".into()],
        authorize_params: Default::default(),
        revocation_url: Some(format!("{}/revoke", vendor.uri())),
        revocation: Revocation::Token,
        revokes: None,
        consent_revokes: None,
        api: None,
        api_key: Some(connect_registry::ApiKeyAuth {
            label: "Test API key".into(),
            help: "Create one in Settings & API.".into(),
            settings_url: "https://vendor.example/keys?a=1&b=2".into(),
            check_url: format!("{}/v1/notes?page_size=1", vendor.uri()),
            prefix: Some("grn_".into()),
        }),
        org_setup: None,
        tenant: None,
        superseded_by: None,
        pipedream_app_slugs: vec![],
        status: Status::Live,
        probed: NaiveDate::from_ymd_opt(2026, 11, 22).unwrap(),
        icon_svg: None,
        refresh_token_expires_in: None,
    }
}

/// The vendor answers a key check for `key` with `status`, `times` times.
async fn mount_key_check(vendor: &MockServer, key: &str, status: u16, times: u64) {
    Mock::given(method("GET"))
        .and(path("/v1/notes"))
        .and(query_param("page_size", "1"))
        .and(header_matcher(
            "authorization",
            format!("Bearer {key}").as_str(),
        ))
        .respond_with(ResponseTemplate::new(status))
        .expect(times)
        .mount(vendor)
        .await;
}

fn requests_to(requests: &[wiremock::Request], to: &str) -> usize {
    requests
        .iter()
        .filter(|request| request.url.path() == to)
        .count()
}

/// Posts the connect page's key form: the status and the page as served.
async fn post_api_key(app: &axum::Router, path: &str, key: &str) -> (StatusCode, String) {
    let form = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("api_key", key)
        .finish();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(path)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

/// Connects user-a with `pasted`, which the vendor accepts: the key page,
/// the key, the consent, the callback.
async fn connect_with_key(
    app: &axum::Router,
    vendor: &MockServer,
    key: &connect_core::domain::CustomerApiKey,
    pasted: &str,
) {
    let path = new_connect_path(app, key).await;
    let (status, page) = connect_page(app, &path).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("name=api_key"), "{page}");
    let (status, page) = post_api_key(app, &path, pasted).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(!page.contains(pasted.trim()), "{page}");
    let onward = connect_site::test_support::onward_url(&page).unwrap();
    assert!(
        onward.starts_with(&format!("{}/authorize", vendor.uri())),
        "{onward}"
    );
    assert!(
        callback(app, &state_of(&onward), "")
            .await
            .contains("status=connected")
    );
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn an_api_key_app_takes_the_key_before_consent_and_exports_it() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    mount_key_check(&vendor, PASTED_KEY, 200, 1).await;
    mount_key_check(&vendor, "grn_refused", 401, 1).await;
    mount_key_check(&vendor, "grn_forbidden", 403, 1).await;
    mount_key_check(&vendor, "grn_flaky", 502, 1).await;
    let (app, repository, _) = fixture_from(
        pool.clone(),
        vec![api_key_app(&vendor)],
        HashMap::new(),
        "https://connect.example",
    );
    let key = customer(&repository).await;
    let connect_path = new_connect_path(&app, &key).await;

    // The key page comes before the vendor, whatever the URL says.
    for page_path in [connect_path.clone(), format!("{connect_path}?proceed=1")] {
        let (status, page) = connect_page(&app, &page_path).await;
        assert_eq!(status, StatusCode::OK);
        assert!(page.contains("<h1>Connect Test</h1>"), "{page}");
        assert!(page.contains("Test API key"), "{page}");
        assert!(page.contains("Create one in Settings &amp; API."), "{page}");
        assert!(
            page.contains(r#"href="https://vendor.example/keys?a=1&amp;b=2""#),
            "{page}"
        );
        assert!(
            page.contains("<input name=api_key type=password autocomplete=off"),
            "{page}"
        );
        assert!(page.contains("<form method=post>"), "{page}");
    }

    let logs = CapturedLogs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let guard = tracing::subscriber::set_default(subscriber);

    // A value that isn't a key is refused before any request.
    for pasted in ["", "   ", "sk_live_123", "grn_ has space"] {
        let (status, page) = post_api_key(&app, &connect_path, pasted).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{pasted:?}");
        assert!(
            page.contains("That isn't a Test API key. It starts with <code>grn_</code>."),
            "{page}"
        );
        assert!(pasted.trim().is_empty() || !page.contains(pasted.trim()));
    }
    let requests = vendor.received_requests().await.unwrap();
    assert_eq!(requests_to(&requests, "/v1/notes"), 0);

    // One the vendor refuses, or can't check, is pasted again.
    for refused in ["grn_refused", "grn_forbidden"] {
        let (status, page) = post_api_key(&app, &connect_path, refused).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            page.contains("Test API key wasn't accepted. Check it and paste it again."),
            "{page}"
        );
        assert!(!page.contains(refused), "{page}");
    }
    let (status, page) = post_api_key(&app, &connect_path, "grn_flaky").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        page.contains("Couldn't check the key with the vendor. Try again."),
        "{page}"
    );
    assert!(!page.contains("grn_flaky"), "{page}");
    // None of that started a consent.
    let states: i64 = sqlx::query_scalar("SELECT count(*) FROM oauth_states")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(states, 0);
    let (status, page) = connect_page(&app, &connect_path).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("name=api_key"), "{page}");

    // A key the vendor takes goes on to the consent; the page never shows it.
    let (status, page) = post_api_key(&app, &connect_path, &format!("  {PASTED_KEY}\n")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!page.contains(PASTED_KEY), "{page}");
    let onward = connect_site::test_support::onward_url(&page).unwrap();
    assert!(
        onward.starts_with(&format!("{}/authorize", vendor.uri())),
        "{onward}"
    );
    drop(guard);
    let logs = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    for pasted in [PASTED_KEY, "grn_refused", "grn_forbidden", "grn_flaky"] {
        assert!(!logs.contains(pasted), "{logs}");
    }
    let held: Vec<u8> = sqlx::query_scalar("SELECT ciphertext FROM api_key_setups")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        !String::from_utf8_lossy(&held).contains(PASTED_KEY),
        "held in the clear"
    );

    assert!(
        callback(&app, &state_of(&onward), "")
            .await
            .contains("status=connected")
    );
    let held: i64 = sqlx::query_scalar("SELECT count(*) FROM api_key_setups")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(held, 0);

    // Export hands out the key, as stored and with no expiry.
    let (status, body) = export(&app, key.as_str()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["accessToken"], PASTED_KEY);
    assert_eq!(body["expiresAt"], Value::Null);

    // The gateway keeps using the MCP grant.
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"tools":[]}})),
        )
        .expect(1)
        .mount(&vendor)
        .await;
    let gateway = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/user-a/mcp/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(gateway.status(), StatusCode::OK);

    // The key's row never shows up as a connection of its own.
    assert_eq!(
        connected_apps(&app, key.as_str(), "user-a").await,
        ["testapp"]
    );
    vendor.verify().await;
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn a_reconnect_with_a_new_key_replaces_the_old_one() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    mount_key_check(&vendor, PASTED_KEY, 200, 1).await;
    mount_key_check(&vendor, "grn_pasted-key-2", 200, 1).await;
    let (app, repository, _) = fixture_from(
        pool.clone(),
        vec![api_key_app(&vendor)],
        HashMap::new(),
        "https://connect.example",
    );
    let key = customer(&repository).await;
    connect_with_key(&app, &vendor, &key, PASTED_KEY).await;
    assert_eq!(
        export(&app, key.as_str()).await.1["accessToken"],
        PASTED_KEY
    );

    connect_with_key(&app, &vendor, &key, "grn_pasted-key-2").await;
    assert_eq!(
        export(&app, key.as_str()).await.1["accessToken"],
        "grn_pasted-key-2"
    );
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM connections c JOIN grants g ON g.connection_id = c.id WHERE c.app_id = 'testapp:api'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 1);
    assert_eq!(
        connected_apps(&app, key.as_str(), "user-a").await,
        ["testapp"]
    );
    vendor.verify().await;
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn an_api_key_app_without_its_key_exports_needs_reauth_and_keeps_the_mcp_grant() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    mount_key_check(&vendor, PASTED_KEY, 200, 1).await;
    let (app, repository, _) = fixture_from(
        pool.clone(),
        vec![api_key_app(&vendor)],
        HashMap::new(),
        "https://connect.example",
    );
    let key = customer(&repository).await;
    connect_with_key(&app, &vendor, &key, PASTED_KEY).await;
    // With its key: MCP and API, and the export hands the key over.
    assert_eq!(
        listed_access(&app, key.as_str()).await,
        vec![json!(["mcp", "api"]); 3]
    );
    assert_eq!(export(&app, key.as_str()).await.0, StatusCode::OK);

    // An MCP-only grant (connect@'s Granola one, made before keys): every
    // listing says MCP only, and the export's 409 agrees.
    sqlx::query("DELETE FROM connections WHERE app_id = 'testapp:api'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        listed_access(&app, key.as_str()).await,
        vec![json!(["mcp"]); 3]
    );
    let (status, body) = export(&app, key.as_str()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "needs_reauth");
    let status: String =
        sqlx::query_scalar("SELECT status FROM connections WHERE app_id = 'testapp'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status, "active");
}

#[tokio::test]
async fn disconnecting_an_api_key_app_deletes_the_key_and_never_sends_it_to_the_vendor() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    mount_key_check(&vendor, PASTED_KEY, 200, 1).await;
    // The MCP grant is revoked as for any app.
    mount_revoke(&vendor, 200, 1).await;
    let (app, repository, _) = fixture_from(
        database.pool().clone(),
        vec![api_key_app(&vendor)],
        HashMap::new(),
        "https://connect.example",
    );
    let key = customer(&repository).await;
    connect_with_key(&app, &vendor, &key, PASTED_KEY).await;

    let (status, body) = disconnect(&app, key.as_str(), "user-a", "testapp").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["vendorGrantRevoked"], true);
    assert_eq!(export(&app, key.as_str()).await.0, StatusCode::NOT_FOUND);
    assert!(
        connected_apps(&app, key.as_str(), "user-a")
            .await
            .is_empty()
    );
    vendor.verify().await;
    let requests = vendor.received_requests().await.unwrap();
    assert_eq!(requests_to(&requests, "/revoke"), 1);
    // The key went to the vendor once, to its check, and nowhere else.
    let carrying: Vec<String> = requests
        .iter()
        .filter(|request| {
            String::from_utf8_lossy(&request.body).contains(PASTED_KEY)
                || request.url.as_str().contains(PASTED_KEY)
                || request
                    .headers
                    .values()
                    .any(|value| value.to_str().unwrap_or_default().contains(PASTED_KEY))
        })
        .map(|request| request.url.path().to_owned())
        .collect();
    assert_eq!(carrying, ["/v1/notes"]);
}

#[tokio::test]
async fn an_api_key_app_never_starts_a_consent_without_its_key() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::Cimd, 3600, false, 0).await;
    let apps: &'static [App] = Box::leak(vec![api_key_app(&vendor)].into_boxed_slice());
    let repository = Arc::new(PostgresRepository::new(database.pool().clone()));
    let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
    )));
    let oauth = OAuthService::new(
        repository.clone(),
        cipher,
        Arc::new(VendorOAuth::new().unwrap()),
        apps,
        Url::parse("https://connect.example").unwrap(),
        HashMap::new(),
    );
    let key = customer(&repository).await;
    let customer_id = repository.authenticate(key.as_str()).await.unwrap();
    let session = oauth
        .create_session(
            customer_id,
            "user-a".into(),
            "testapp".into(),
            Some("https://customer.example/done".into()),
        )
        .await
        .unwrap();
    let token = session.connect_url.rsplit('/').next().unwrap();

    assert!(matches!(
        oauth.authorize(token).await,
        Err(connect_core::domain::Error::InvalidRequest(
            "api_key_required"
        ))
    ));
    // Nothing reached the vendor: no discovery, no consent.
    assert!(vendor.received_requests().await.unwrap().is_empty());
}

/// `access` reads the stored grants the way export does, on the catalog's own
/// entries: Granola's API is the user's key on its `:api` row, Drive's is a
/// current grant from its API OAuth, Dialpad's is the MCP grant itself.
#[test]
fn connection_access_follows_the_stored_grants_not_the_catalog() {
    use connect_connections::domain::{ApiLeg, ConnectionStatus, oauth::connection_access};
    let apps = connect_registry::all_apps().unwrap();
    let app = |id: &str| apps.iter().find(|app| app.id.as_str() == id).unwrap();
    let leg = |issuer: &str, api_row| ApiLeg {
        issuer: Some(issuer.to_owned()),
        api_row,
    };
    let mcp = vec![Access::Mcp];
    let both = vec![Access::Mcp, Access::Api];

    let granola = app("granola");
    assert!(granola.api_key.is_some() && granola.access.contains(&Access::Api));
    let vendor = "https://mcp-auth.granola.ai";
    assert_eq!(connection_access(granola, &[], &leg(vendor, None)), mcp);
    assert_eq!(
        connection_access(
            granola,
            &[],
            &leg(vendor, Some(ConnectionStatus::NeedsReauth))
        ),
        mcp
    );
    assert_eq!(
        connection_access(granola, &[], &leg(vendor, Some(ConnectionStatus::Active))),
        both
    );

    let drive = app("google_drive");
    let api = drive.api.as_ref().unwrap();
    assert!(api.serves_mcp);
    assert_eq!(
        connection_access(drive, &api.scopes, &leg("connect:api", None)),
        both
    );
    // A grant from before `openid` still serves; one without Drive's scope doesn't.
    let without = |dropped: &str| -> Vec<String> {
        api.scopes
            .iter()
            .filter(|scope| scope.as_str() != dropped)
            .cloned()
            .collect()
    };
    assert_eq!(
        connection_access(drive, &without("openid"), &leg("connect:api", None)),
        both
    );
    assert_eq!(
        connection_access(
            drive,
            &without("https://www.googleapis.com/auth/drive"),
            &leg("connect:api", None)
        ),
        mcp
    );
    assert_eq!(
        connection_access(
            drive,
            &api.scopes,
            &leg("https://accounts.google.com", None)
        ),
        mcp
    );

    let dialpad = app("dialpad");
    assert!(dialpad.api.is_none() && dialpad.api_key.is_none());
    assert_eq!(connection_access(dialpad, &[], &leg(vendor, None)), both);

    let mcp_only = apps.iter().find(|app| app.access == [Access::Mcp]).unwrap();
    assert_eq!(
        connection_access(mcp_only, &[], &leg(vendor, Some(ConnectionStatus::Active))),
        mcp
    );
}

/// The testapp OAuthService the `fixture` router runs, over the same
/// database, for what no route reaches: the idle-grant sweep.
fn fixture_oauth(pool: sqlx::PgPool, apps: &'static [App]) -> OAuthService {
    OAuthService::new(
        Arc::new(PostgresRepository::new(pool)),
        Arc::new(EnvelopeCipher::new(Arc::new(
            LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
        ))),
        Arc::new(VendorOAuth::new().unwrap()),
        apps,
        Url::parse("https://connect.example").unwrap(),
        HashMap::from([(
            "testapp".into(),
            Client {
                id: "own-client".into(),
                secret: Some("own-secret".to_owned().into()),
                kind: ClientRegistration::OwnApp,
            },
        )]),
    )
}

/// user-a's testapp grant's `refresh_by`, as hours from now.
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn refresh_by_hours(pool: &sqlx::PgPool) -> Option<i64> {
    sqlx::query_scalar::<_, Option<chrono::DateTime<chrono::Utc>>>(
        "SELECT g.refresh_by FROM grants g JOIN connections c ON c.id = g.connection_id \
         WHERE c.external_user_id = 'user-a' AND c.app_id = 'testapp'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .map(|by| (by - chrono::Utc::now()).num_minutes().div_euclid(60) + 1)
}

/// What five days without a call does to a grant's refresh-by time.
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn let_refresh_by_pass(pool: &sqlx::PgPool) {
    sqlx::query("UPDATE grants SET refresh_by = now() - interval '1 second'")
        .execute(pool)
        .await
        .unwrap();
}

/// Mounts a token endpoint whose answers name a seven-day refresh token, as
/// GitHub's do: `refreshes` refresh answers, each with a new refresh token.
async fn vendor_naming_refresh_lifetime(vendor: &MockServer, refreshes: u64) {
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "first-token", "refresh_token": "refresh-secret",
            "token_type": "Bearer", "expires_in": 172_800,
            "refresh_token_expires_in": 604_800, "scope": "read"
        })))
        .with_priority(1)
        .mount(vendor)
        .await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "refreshed-token", "refresh_token": "next-refresh",
            "token_type": "Bearer", "expires_in": 172_800,
            "refresh_token_expires_in": 604_800, "scope": "read"
        })))
        .with_priority(1)
        .expect(refreshes)
        .mount(vendor)
        .await;
}

// Netlify's refresh tokens last seven days and roll on every refresh, its
// access tokens two: a grant nobody used for a week died, because Connect
// refreshed only on use. Now it refreshes two days before the end.
#[tokio::test]
async fn an_unused_grant_refreshes_before_its_refresh_token_ends() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    vendor_naming_refresh_lifetime(&vendor, 1).await;
    let (app, repository, apps) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    // Refreshed five days in: two before a seven-day token ends.
    assert_eq!(refresh_by_hours(database.pool()).await, Some(5 * 24));
    let oauth = fixture_oauth(database.pool().clone(), apps);
    assert_eq!(oauth.refresh_idle_grants().await.unwrap(), 0);
    let (_, body) = export(&app, key.as_str()).await;
    assert_eq!(body["accessToken"], "first-token");

    let_refresh_by_pass(database.pool()).await;
    assert_eq!(oauth.refresh_idle_grants().await.unwrap(), 1);
    assert_eq!(refresh_by_hours(database.pool()).await, Some(5 * 24));
    assert_eq!(oauth.refresh_idle_grants().await.unwrap(), 0);
    let (_, body) = export(&app, key.as_str()).await;
    assert_eq!(body["accessToken"], "refreshed-token");
    vendor.verify().await;
}

// A call after the refresh-by time refreshes too, before the sweep gets to it.
#[tokio::test]
async fn a_grant_used_past_its_refresh_by_refreshes() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    vendor_naming_refresh_lifetime(&vendor, 1).await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let_refresh_by_pass(database.pool()).await;
    let (_, body) = export(&app, &key).await;
    assert_eq!(body["accessToken"], "refreshed-token");
    assert_eq!(refresh_by_hours(database.pool()).await, Some(5 * 24));
    vendor.verify().await;
}

// Netlify's answers don't name the lifetime; its registry entry does.
#[tokio::test]
async fn an_apps_known_refresh_lifetime_applies_when_the_vendor_names_none() {
    let database = TestDatabase::new().await;
    // The plain vendor: no lifetime, a new refresh token on each refresh.
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 1).await;
    let (_, repository, apps) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let mut testapp = apps[0].clone();
    testapp.refresh_token_expires_in = Some(604_800);
    let own_apps = HashMap::from([(
        "testapp".into(),
        Client {
            id: "own-client".into(),
            secret: Some("own-secret".to_owned().into()),
            kind: ClientRegistration::OwnApp,
        },
    )]);
    let (app, _, apps) = fixture_from(
        database.pool().clone(),
        vec![testapp],
        own_apps,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    assert_eq!(refresh_by_hours(database.pool()).await, Some(5 * 24));
    let_refresh_by_pass(database.pool()).await;
    let oauth = fixture_oauth(database.pool().clone(), apps);
    assert_eq!(oauth.refresh_idle_grants().await.unwrap(), 1);
    assert_eq!(refresh_by_hours(database.pool()).await, Some(5 * 24));
    vendor.verify().await;
}

// A refresh that keeps the old refresh token can't move its end, so Connect
// stops refreshing early and leaves the grant to its users.
#[tokio::test]
async fn a_refresh_token_kept_from_before_ends_early_refreshes() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "first-token", "refresh_token": "refresh-secret",
            "token_type": "Bearer", "expires_in": 172_800,
            "refresh_token_expires_in": 604_800, "scope": "read"
        })))
        .with_priority(1)
        .mount(&vendor)
        .await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "refreshed-token", "token_type": "Bearer",
            "expires_in": 172_800, "refresh_token_expires_in": 604_800
        })))
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let_refresh_by_pass(database.pool()).await;
    let (_, body) = export(&app, &key).await;
    assert_eq!(body["accessToken"], "refreshed-token");
    assert_eq!(refresh_by_hours(database.pool()).await, None);
    vendor.verify().await;
}

#[test]
fn refresh_by_leaves_two_days_or_half_the_lifetime() {
    use chrono::{Duration, Utc};

    use connect_connections::domain::refresh_by;
    let now = Utc::now();
    assert_eq!(
        refresh_by(now, Duration::days(7)),
        Some(now + Duration::days(5))
    );
    assert_eq!(
        refresh_by(now, Duration::days(30)),
        Some(now + Duration::days(28))
    );
    assert_eq!(
        refresh_by(now, Duration::hours(2)),
        Some(now + Duration::hours(1))
    );
    assert_eq!(refresh_by(now, Duration::seconds(59)), None);
}

/// user-a's testapp grant's `refresh_by`, as seconds from now.
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn refresh_by_seconds(pool: &sqlx::PgPool) -> Option<i64> {
    sqlx::query_scalar::<_, Option<chrono::DateTime<chrono::Utc>>>(
        "SELECT g.refresh_by FROM grants g JOIN connections c ON c.id = g.connection_id \
         WHERE c.external_user_id = 'user-a' AND c.app_id = 'testapp'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .map(|by| (by - chrono::Utc::now()).num_seconds())
}

// Atlassian's 2026-11-23 auth outage: its token endpoint answered 503s and
// timeouts for an hour. A refresh it never answered had rotated the refresh
// token, which Atlassian takes back only within a ten-minute reuse interval,
// and the grant sat untried until a call 47 minutes later got 403: a dead
// grant out of an outage. A refresh the vendor failed now leaves the grant
// due a minute on, and the sweep tries it again inside that window.
#[tokio::test]
async fn a_refresh_the_vendor_failed_is_tried_again_by_the_sweep() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 30, false, 0).await;
    let (app, repository, apps) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    assert_eq!(refresh_by_seconds(database.pool()).await, None);
    // The outage: four tries, four 503s.
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(4)
        .with_priority(1)
        .expect(4)
        .mount(&vendor)
        .await;
    let (status, body) = export(&app, key.as_str()).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    let due = refresh_by_seconds(database.pool()).await.unwrap();
    assert!((50..=60).contains(&due), "refresh_by {due}s out");

    // The vendor is back and nobody calls: the sweep refreshes the grant
    // with the refresh token it still holds, and saves the rotated one.
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=refresh-secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "refreshed-token", "refresh_token": "rotated-refresh",
            "token_type": "Bearer", "expires_in": 3600, "scope": "read"
        })))
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let oauth = fixture_oauth(database.pool().clone(), apps);
    assert_eq!(oauth.refresh_idle_grants().await.unwrap(), 0);
    let_refresh_by_pass(database.pool()).await;
    assert_eq!(oauth.refresh_idle_grants().await.unwrap(), 1);
    // Settled: the vendor named no refresh lifetime, so nothing is due.
    assert_eq!(refresh_by_seconds(database.pool()).await, None);
    assert_eq!(oauth.refresh_idle_grants().await.unwrap(), 0);
    let (status, body) = export(&app, key.as_str()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accessToken"], "refreshed-token");
    vendor.verify().await;
}

// The sweep refreshes grant after grant and comes back a minute on, so a
// vendor that fails gets the shared patience there (three quick tries), not a
// request's: one vendor down can't hold the rest of the batch past a reuse
// interval.
#[tokio::test]
async fn the_sweep_keeps_its_short_patience_with_a_failing_vendor() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, repository, apps) = fixture(
        database.pool().clone(),
        &vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("Macro", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    assert!(
        callback(&app, &state, "")
            .await
            .contains("status=connected")
    );
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "1")
                .set_body_json(json!({"message": "Too many requests"})),
        )
        .with_priority(1)
        .expect(3)
        .mount(&vendor)
        .await;
    let_refresh_by_pass(database.pool()).await;
    let oauth = fixture_oauth(database.pool().clone(), apps);
    let started = std::time::Instant::now();
    assert_eq!(oauth.refresh_idle_grants().await.unwrap(), 1);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    // Still due: the next sweep tries again.
    assert!(refresh_by_seconds(database.pool()).await.unwrap() <= 0);
    vendor.verify().await;
}

// The minute never pushes back a refresh already due sooner.
#[tokio::test]
async fn a_failed_refresh_keeps_a_sooner_refresh_by() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key) = connected_for_refresh(&database, &vendor).await;
    let_refresh_by_pass(database.pool()).await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(503))
        .with_priority(1)
        .expect(4)
        .mount(&vendor)
        .await;
    let (status, body) = export(&app, &key).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert!(refresh_by_seconds(database.pool()).await.unwrap() <= 0);
    vendor.verify().await;
}
