use std::{collections::HashMap, sync::Arc};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::NaiveDate;
use connect_registry::{
    Access, ApiOAuth, ApiTokenRequest, App, AppId, ClientRegistration, Connector, Status,
};
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use tower::ServiceExt as _;
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_string_contains, header as header_matcher, method, path},
};

use crate::{
    oauth_test::callback,
    router::{Components, router},
};
use connect_api_connectors::outbound::google_drive::GoogleDriveApi;
use connect_connections::{
    domain::{
        GrantCipher,
        oauth::{Client, OAuthService},
    },
    outbound::{
        cipher::{EnvelopeCipher, LocalKeyWrapper},
        oauth::VendorOAuth,
    },
};
use connect_store::{PostgresRepository, test_support::TestDatabase};

const TOOLS: usize = 14;
const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive";
/// What the connector asked for before 2026-11-06.
const OLD_SCOPES: &str =
    "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/drive.file";

fn api(server: &MockServer) -> GoogleDriveApi {
    GoogleDriveApi::with_base_url(Url::parse(&server.uri()).unwrap()).unwrap()
}

async fn gateway_fixture(pool: sqlx::PgPool, vendor: &MockServer) -> (axum::Router, String) {
    gateway_fixture_with_homes(pool, vendor, None).await
}

/// [`gateway_fixture`] with Slack Homes recording each tool call.
async fn gateway_fixture_with_homes(
    pool: sqlx::PgPool,
    vendor: &MockServer,
    slack_homes: Option<connect_api_connectors::domain::slack_home::SlackHomes>,
) -> (axum::Router, String) {
    let scopes = vec![DRIVE_SCOPE.to_owned()];
    let app = App {
        id: AppId::parse("google_drive").unwrap(),
        name: "Google Drive".into(),
        description: "Drive".into(),
        access: vec![Access::Mcp, Access::Api],
        connector: Connector::Api,
        mcp_url: String::new(),
        client_registration: ClientRegistration::OwnApp,
        customer_app: false,
        scopes: scopes.clone(),
        authorize_params: Default::default(),
        api: Some(ApiOAuth {
            authorization_url: format!("{}/auth", vendor.uri()),
            token_url: format!("{}/token", vendor.uri()),
            scopes,
            scope_separator: " ".into(),
            scope_param: "scope".into(),
            authorize_params: Default::default(),
            token_request: ApiTokenRequest::FormPost,
            token_response: Default::default(),
            legacy_scopes: Default::default(),
            serves_mcp: true,
            revocation_url: None,
            revocation: connect_registry::Revocation::Token,
            revokes: None,
        }),
        revocation_url: None,
        revocation: connect_registry::Revocation::Token,
        revokes: None,
        consent_revokes: None,
        api_key: None,
        org_setup: None,
        tenant: None,
        superseded_by: None,
        pipedream_app_slugs: vec![],
        status: Status::Live,
        probed: NaiveDate::from_ymd_opt(2026, 11, 5).unwrap(),
        icon_svg: None,
        refresh_token_expires_in: None,
    };
    let apps: &'static [App] = Box::leak(vec![app].into_boxed_slice());
    let repository = Arc::new(PostgresRepository::new(pool));
    let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
    )));
    let oauth = Arc::new(OAuthService::new(
        repository.clone(),
        cipher,
        Arc::new(VendorOAuth::new().unwrap()),
        apps,
        Url::parse("https://connect.example").unwrap(),
        HashMap::from([(
            "google_drive".into(),
            Client {
                id: "own-client".into(),
                secret: Some("own-secret".to_owned().into()),
                kind: ClientRegistration::OwnApp,
            },
        )]),
    ));
    let router = router(Components {
        google_drive: api(vendor),
        google_apis: connect_api_connectors::outbound::google_rest::GoogleApis::with_base_url(
            Url::parse(&vendor.uri()).unwrap(),
        )
        .unwrap(),
        slack: connect_api_connectors::outbound::slack::SlackApi::with_base_url(
            Url::parse(&vendor.uri()).unwrap(),
        )
        .unwrap(),
        autodesk: connect_api_connectors::outbound::autodesk::AutodeskApi::with_base_url(
            Url::parse(&vendor.uri()).unwrap(),
        )
        .unwrap(),
        highlevel: connect_api_connectors::outbound::highlevel::HighLevelApi::with_base_url(
            Url::parse(&vendor.uri()).unwrap(),
        )
        .unwrap(),
        slack_homes,
        ..Components::new(apps, repository.clone(), oauth).unwrap()
    });
    let key = repository
        .create_customer_with_origins("customer", &["https://customer.example".into()])
        .await
        .unwrap();
    (router, key.as_str().to_owned())
}

fn token_response(access_token: &str) -> ResponseTemplate {
    token_response_with_scope(access_token, DRIVE_SCOPE)
}

fn token_response_with_scope(access_token: &str, scope: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "access_token": access_token, "refresh_token": "refresh", "token_type": "Bearer",
        "expires_in": 3600, "scope": scope,
    }))
}

async fn connect(router: &axum::Router, key: &str) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/connect-sessions")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "external_user_id": "user-a", "app_id": "google_drive",
                        "redirect_url": "https://customer.example/done",
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&body).unwrap();
    let path = Url::parse(body["connect_url"].as_str().unwrap())
        .unwrap()
        .path()
        .to_owned();
    let response = router
        .clone()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let location = response.headers()[header::LOCATION].to_str().unwrap();
    let authorization = Url::parse(location).unwrap();
    assert_eq!(authorization.path(), "/auth");
    let state = authorization
        .query_pairs()
        .find(|(name, _)| name == "state")
        .unwrap()
        .1
        .into_owned();
    callback(router, &state, "").await;
}

async fn rpc(router: &axum::Router, key: &str, message: Value) -> (StatusCode, Value) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/user-a/mcp/google_drive")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(message.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn gateway_speaks_mcp_and_calls_drive_with_the_users_token() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(token_response("drive-token"))
        .mount(&vendor)
        .await;
    Mock::given(method("GET"))
        .and(path("/drive/v3/files/a"))
        .and(header_matcher("authorization", "Bearer drive-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a", "name": "A"})))
        .expect(1)
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;

    let (status, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(
        body["result"]["serverInfo"]["name"],
        "macro-connect-google-drive"
    );

    let (status, _) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    )
    .await;
    assert_eq!(body["result"]["tools"].as_array().unwrap().len(), TOOLS);

    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "get_file_metadata", "arguments": {"fileId": "a"},
        }}),
    )
    .await;
    assert_eq!(body["id"], 3);
    assert_eq!(body["result"]["isError"], false);
    assert_eq!(body["result"]["structuredContent"]["title"], "A");

    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "nope"}}),
    )
    .await;
    assert_eq!(body["error"]["code"], -32602);

    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 5, "method": "resources/list"}),
    )
    .await;
    assert_eq!(body["error"]["code"], -32601);

    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/users/user-a/mcp/google_drive")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn gateway_refreshes_on_a_401_and_calls_again() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .and(body_string_contains("authorization_code"))
        .respond_with(token_response("stale"))
        .mount(&vendor)
        .await;
    Mock::given(path("/token"))
        .and(body_string_contains("refresh_token"))
        .respond_with(token_response("fresh"))
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .and(header_matcher("authorization", "Bearer stale"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .and(header_matcher("authorization", "Bearer fresh"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a"})))
        .expect(1)
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;

    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
            "name": "get_file_metadata", "arguments": {"fileId": "a"},
        }}),
    )
    .await;
    assert_eq!(body["result"]["structuredContent"]["id"], "a");
}

/// A grant whose scopes came back as `scope`, then a tools/list and a refresh-free read.
async fn gateway_with_grant(scope: &str) -> (TestDatabase, MockServer, axum::Router, String) {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(token_response_with_scope("drive-token", scope))
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;
    (database, vendor, router, key)
}

async fn list_tools(router: &axum::Router, key: &str) -> (StatusCode, Value) {
    rpc(
        router,
        key,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .await
}

#[tokio::test]
async fn an_old_narrow_grant_needs_reauth_until_the_user_consents_again() {
    let (_database, vendor, router, key) = gateway_with_grant(OLD_SCOPES).await;
    let (status, body) = list_tools(&router, &key).await;
    assert_eq!(body["error"], "needs_reauth", "{status}");

    vendor.reset().await;
    Mock::given(path("/token"))
        .respond_with(token_response("new-token"))
        .mount(&vendor)
        .await;
    connect(&router, &key).await;
    let (status, body) = list_tools(&router, &key).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["result"]["tools"].as_array().unwrap().len(), TOOLS);
}

#[tokio::test]
async fn unticking_drive_at_consent_needs_reauth_instead_of_failing_calls() {
    let (_database, _vendor, router, key) = gateway_with_grant("openid email").await;
    let (_, body) = list_tools(&router, &key).await;
    assert_eq!(body["error"], "needs_reauth");
}

#[tokio::test]
async fn a_current_grant_passes_with_scopes_in_any_order() {
    let scope = format!("openid {DRIVE_SCOPE} email");
    let (_database, _vendor, router, key) = gateway_with_grant(&scope).await;
    let (status, _) = list_tools(&router, &key).await;
    assert_eq!(status, StatusCode::OK);
}

async fn refresh_then_check(refresh_body: Value) -> StatusCode {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .and(body_string_contains("authorization_code"))
        .respond_with(token_response("stale"))
        .mount(&vendor)
        .await;
    Mock::given(path("/token"))
        .and(body_string_contains("refresh_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(refresh_body))
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .and(header_matcher("authorization", "Bearer stale"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .and(header_matcher("authorization", "Bearer fresh"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a"})))
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;
    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
            "name": "get_file_metadata", "arguments": {"fileId": "a"},
        }}),
    )
    .await;
    assert_eq!(body["result"]["structuredContent"]["id"], "a");
    list_tools(&router, &key).await.0
}

#[tokio::test]
async fn a_refresh_keeps_a_current_grant_current() {
    let status = refresh_then_check(json!({
        "access_token": "fresh", "token_type": "Bearer", "expires_in": 3600, "scope": DRIVE_SCOPE,
    }))
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_refresh_without_a_scope_keeps_the_stored_one() {
    let status = refresh_then_check(json!({
        "access_token": "fresh", "token_type": "Bearer", "expires_in": 3600,
    }))
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn gateway_without_a_connection_is_not_found() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    let (status, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "not_found");
}

#[tokio::test]
async fn an_rmcp_client_can_use_the_server() {
    use rmcp::{
        ServiceExt as _,
        transport::{
            StreamableHttpClientTransport,
            streamable_http_client::StreamableHttpClientTransportConfig,
        },
    };

    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(token_response("drive-token"))
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });

    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!(
            "http://{address}/v1/users/user-a/mcp/google_drive"
        ))
        .auth_header(key),
    );
    let client = ().serve(transport).await.unwrap();
    let tools = client.list_all_tools().await.unwrap();
    assert_eq!(tools.len(), TOOLS);
    client.cancel().await.unwrap();
}

/// Homes with no Slack bots: recording only.
struct NoBots;

#[async_trait::async_trait]
impl connect_core::domain::ports::SlackBots for NoBots {
    async fn slack_bot(
        &self,
        _: uuid::Uuid,
        _: &str,
    ) -> Result<Option<connect_core::domain::ports::SlackBot>, connect_core::domain::Error> {
        Ok(None)
    }

    async fn forget_slack_bot(&self, _: uuid::Uuid) -> Result<(), connect_core::domain::Error> {
        Ok(())
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "tests read Connect's own database with runtime-checked queries"
)]
async fn recorded_calls(pool: &sqlx::PgPool) -> Vec<(String, bool)> {
    sqlx::query_as("SELECT tool, ok FROM tool_calls ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn gateway_records_each_tool_call_and_never_its_arguments() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(token_response("drive-token"))
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a"})))
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/missing"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(json!({"error": {"message": "nope"}})),
        )
        .mount(&vendor)
        .await;
    let homes = connect_api_connectors::domain::slack_home::SlackHomes::new(
        Arc::new(connect_store::PgSlackHomeStore::new(
            database.pool().clone(),
        )),
        Arc::new(
            connect_api_connectors::outbound::slack::SlackApi::with_base_url(
                Url::parse(&vendor.uri()).unwrap(),
            )
            .unwrap(),
        ),
        Arc::new(NoBots),
        &Url::parse("https://connect.example/").unwrap(),
    );
    let (router, key) =
        gateway_fixture_with_homes(database.pool().clone(), &vendor, Some(homes)).await;
    connect(&router, &key).await;

    for (id, file) in [(1, "a"), (2, "missing")] {
        let (status, body) = rpc(
            &router,
            &key,
            json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {
                "name": "get_file_metadata", "arguments": {"fileId": file},
            }}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["result"]["isError"], file == "missing");
    }
    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "nope"}}),
    )
    .await;
    assert_eq!(body["error"]["code"], -32602);

    let mut calls = Vec::new();
    for _ in 0..100 {
        calls = recorded_calls(database.pool()).await;
        if calls.len() >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(
        calls,
        [
            ("get_file_metadata".to_owned(), true),
            ("get_file_metadata".to_owned(), false)
        ]
    );
}

/// Every answered API connector request is one `mcp_request`, a tool's
/// failure and a notification included; a refused one isn't.
#[tokio::test]
async fn each_api_connector_request_is_metered_once() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(token_response("drive-token"))
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a"})))
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/missing"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(json!({"error": {"message": "nope"}})),
        )
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;
    let call = |id: u32, file: &str| {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {
            "name": "get_file_metadata", "arguments": {"fileId": file},
        }})
    };

    for (expected, status, message) in [
        (
            1,
            StatusCode::OK,
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
        ),
        (2, StatusCode::OK, call(2, "a")),
        (3, StatusCode::OK, call(3, "missing")),
        (
            4,
            StatusCode::ACCEPTED,
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        ),
    ] {
        let (answered, _) = rpc(&router, &key, message.clone()).await;
        assert_eq!(answered, status, "{message}");
        assert_eq!(
            crate::gateway_test::mcp_requests(&router, &key).await,
            expected,
            "{message}"
        );
    }
}

#[tokio::test]
async fn a_connection_that_needs_reauth_is_not_metered() {
    let (_database, _vendor, router, key) = gateway_with_grant(OLD_SCOPES).await;
    let (status, body) = list_tools(&router, &key).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "needs_reauth");
    assert_eq!(crate::gateway_test::mcp_requests(&router, &key).await, 0);
}
