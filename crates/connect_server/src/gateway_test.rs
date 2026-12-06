use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use connect_registry::ClientRegistration;
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use tower::ServiceExt as _;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{
        body_bytes, body_json, body_string_contains, header as header_matcher, method, path,
    },
};

use crate::oauth_test::{callback, fixture, start, vendor_server};
use connect_store::test_support::TestDatabase;

pub(crate) async fn connected(
    pool: sqlx::PgPool,
    vendor: &MockServer,
) -> (axum::Router, String, String) {
    let (app, repository, _) = fixture(
        pool,
        vendor,
        ClientRegistration::OwnApp,
        "https://connect.example",
    );
    let key = repository
        .create_customer_with_origins("customer", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    callback(&app, &state, "").await;
    let other_key = repository.create_customer("other customer").await.unwrap();
    (app, key.as_str().to_owned(), other_key.as_str().to_owned())
}

fn request(method: Method, key: &str, body: Body) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri("/v1/users/user-a/mcp/testapp")
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header(header::CONTENT_TYPE, "application/json")
        .header("mcp-protocol-version", "2025-06-18")
        .header("mcp-session-id", "client-session")
        .body(body)
        .unwrap()
}

async fn json_response(response: axum::response::Response) -> Value {
    serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap()
}

#[tokio::test]
async fn forwards_json_headers_and_isolates_customers() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .and(header_matcher("mcp-session-id", "client-session"))
        .and(header_matcher(
            "user-agent",
            connect_core::outbound::USER_AGENT,
        ))
        .and(header_matcher("mcp-protocol-version", "2025-06-18"))
        .and(body_string_contains("tools/list"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("mcp-session-id", "vendor-session")
                .set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"tools":[]}})),
        )
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/mcp"))
        .respond_with(ResponseTemplate::new(202))
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key, other_key) = connected(pool, &vendor).await;
    let response = app
        .clone()
        .oneshot(request(
            Method::POST,
            &key,
            Body::from(json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string()),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["mcp-session-id"], "vendor-session");
    assert_eq!(json_response(response).await["result"]["tools"], json!([]));
    let response = app
        .clone()
        .oneshot(request(Method::DELETE, &key, Body::empty()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let response = app
        .clone()
        .oneshot(request(Method::GET, &other_key, Body::empty()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_response(response).await["app_id"], "testapp");
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/v1/users/user-a/mcp/unknown")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_response(response).await["app_id"], "unknown");
}

#[tokio::test]
async fn forwards_vendor_rate_limit_headers_without_cookie() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    Mock::given(method("GET"))
        .and(path("/mcp"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "7")
                .insert_header("x-ratelimit-remaining", "0")
                .insert_header("set-cookie", "a=b"),
        )
        .with_priority(1)
        .mount(&vendor)
        .await;
    let (app, key, _) = connected(pool, &vendor).await;
    let response = app
        .oneshot(request(Method::GET, &key, Body::empty()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers()[header::RETRY_AFTER], "7");
    assert_eq!(response.headers()["x-ratelimit-remaining"], "0");
    assert!(!response.headers().contains_key(header::SET_COOKIE));
}

#[tokio::test]
async fn streams_sse_and_preserves_content_type() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    Mock::given(method("GET"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw("event: message\ndata: hello\n\n", "text/event-stream"),
        )
        .with_priority(1)
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key, _) = connected(pool, &vendor).await;
    let response = app
        .oneshot(request(Method::GET, &key, Body::empty()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    assert_eq!(
        response.into_body().collect().await.unwrap().to_bytes(),
        "event: message\ndata: hello\n\n"
    );
}

#[tokio::test]
async fn unauthorized_refreshes_and_retries_once() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 1).await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer refreshed-token"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"result":{"tools":[{"name":"read"}]}})),
        )
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key, _) = connected(pool, &vendor).await;
    let response = app
        .oneshot(request(
            Method::POST,
            &key,
            Body::from(json!({"method":"tools/list"}).to_string()),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_response(response).await["result"]["tools"][0]["name"],
        "read"
    );
}

#[tokio::test]
async fn large_post_is_forwarded_without_retry() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .and(body_bytes(vec![
            b'x';
            connect_gateway::test_support::RETRY_BODY_LIMIT
                + 1
        ]))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key, _) = connected(pool, &vendor).await;
    let response = app
        .oneshot(request(
            Method::POST,
            &key,
            Body::from(vec![
                b'x';
                connect_gateway::test_support::RETRY_BODY_LIMIT + 1
            ]),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn refused_session_end_costs_no_refresh() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    Mock::given(method("DELETE"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key, _) = connected(pool, &vendor).await;
    let response = app
        .oneshot(request(Method::DELETE, &key, Body::empty()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn forwards_the_2026_routing_headers() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    // GitHub's and Google's servers answer 400 without these (dev, 2026-11-12).
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("mcp-protocol-version", "2026-07-28"))
        .and(header_matcher("mcp-method", "tools/call"))
        .and(header_matcher("mcp-name", "read"))
        .and(header_matcher("mcp-param-region", "us"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("mcp-result-type", "complete")
                .set_body_json(json!({"result":{"content":[]}})),
        )
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key, _) = connected(pool.clone(), &vendor).await;
    let mut request = request(
        Method::POST,
        &key,
        Body::from(json!({"method":"tools/call","params":{"name":"read"}}).to_string()),
    );
    let headers = request.headers_mut();
    headers.insert("mcp-protocol-version", "2026-07-28".parse().unwrap());
    headers.insert("mcp-method", "tools/call".parse().unwrap());
    headers.insert("mcp-name", "read".parse().unwrap());
    headers.insert("mcp-param-region", "us".parse().unwrap());
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["mcp-result-type"], "complete");
    // A vendor MCP server's tool call is the connect funnel's first one too.
    let first: Vec<String> =
        sqlx::query_scalar("SELECT detail FROM funnel_events WHERE step = 'first_tool_call'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(first, ["read"]);
}

#[tokio::test]
async fn initialize_past_the_handshake_is_asked_at_the_last_version_with_one() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    // rmcp 3.9 opens with `initialize` at 2026-07-28, which has none, and
    // seven vendors refused it through the gateway (dev, 2026-11-12).
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("mcp-protocol-version", "2025-11-25"))
        .and(body_json(json!({
            "jsonrpc": "2.0",
            "id": 0,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "rmcp", "version": "3.9.0"},
            },
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-11-25"}}),
        ))
        .expect(1)
        .mount(&vendor)
        .await;
    // An older version is the client's to ask for, and goes through as sent.
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("mcp-protocol-version", "2025-06-18"))
        .and(body_string_contains(r#""protocolVersion":"2025-06-18""#))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-06-18"}}),
        ))
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key, _) = connected(pool, &vendor).await;
    let initialize = |version: &str| {
        let mut request = request(
            Method::POST,
            &key,
            Body::from(
                json!({
                    "jsonrpc": "2.0",
                    "id": 0,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": version,
                        "capabilities": {},
                        "clientInfo": {"name": "rmcp", "version": "3.9.0"},
                    },
                })
                .to_string(),
            ),
        );
        let headers = request.headers_mut();
        headers.insert("mcp-protocol-version", version.parse().unwrap());
        headers.insert("mcp-method", "initialize".parse().unwrap());
        request
    };
    let response = app.clone().oneshot(initialize("2026-07-28")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_response(response).await["result"]["protocolVersion"],
        "2025-11-25"
    );
    let response = app.oneshot(initialize("2025-06-18")).await.unwrap();
    assert_eq!(
        json_response(response).await["result"]["protocolVersion"],
        "2025-06-18"
    );
}

/// The customer's `mcp_request` usage so far this period.
pub(crate) async fn mcp_requests(app: &axum::Router, key: &str) -> u64 {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/account/usage")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    json_response(response).await["totals"]["mcp_request"]
        .as_u64()
        .unwrap_or(0)
}

/// Every answered vendor request is one `mcp_request`: JSON, an event
/// stream, and a request sent again after a refresh (one, not two).
#[tokio::test]
async fn each_vendor_mcp_request_is_metered_once() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 1).await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .and(body_string_contains("tools/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"result": {"tools": []}})))
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .and(body_string_contains("ping"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string("event: message\ndata: {\"result\":{}}\n\n"),
        )
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer first-token"))
        .and(body_string_contains("tools/call"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .and(header_matcher("authorization", "Bearer refreshed-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"result": {}})))
        .expect(1)
        .mount(&vendor)
        .await;
    let (app, key, _) = connected(pool, &vendor).await;
    assert_eq!(mcp_requests(&app, &key).await, 0);

    for (expected, message) in [
        (
            1,
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
        ),
        (2, json!({"jsonrpc": "2.0", "id": 2, "method": "ping"})),
        (
            3,
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "read"}}),
        ),
    ] {
        let response = app
            .clone()
            .oneshot(request(Method::POST, &key, Body::from(message.to_string())))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{message}");
        response.into_body().collect().await.unwrap();
        assert_eq!(mcp_requests(&app, &key).await, expected, "{message}");
    }
    vendor.verify().await;
}

/// A request the gateway answers with its own error is not metered: no
/// connection (404), and a vendor that refuses the refreshed token too (502).
#[tokio::test]
async fn failed_vendor_mcp_requests_are_not_metered() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 1).await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .respond_with(ResponseTemplate::new(401))
        .expect(2)
        .mount(&vendor)
        .await;
    let (app, key, _) = connected(pool, &vendor).await;
    let body =
        || Body::from(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string());

    let not_connected = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/user-b/mcp/testapp")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(body())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(not_connected.status(), StatusCode::NOT_FOUND);
    let refused = app
        .clone()
        .oneshot(request(Method::POST, &key, body()))
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(mcp_requests(&app, &key).await, 0);
    vendor.verify().await;
}
