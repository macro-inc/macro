//! The gateway's conformance to the MCP transport spec (Streamable HTTP,
//! 2025-06-18 and 2025-11-25): the handshake, sessions, SSE, and what crosses
//! in headers, both ways, against a vendor that checks the spec the way a
//! strict server would.
//!
//! A new protocol header needs no gateway change, since every header passes
//! but the denied ([`super::headers`]); add a case here only if it matters.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
    response::Response,
};
use connect_registry::ClientRegistration;
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use tower::ServiceExt as _;
use wiremock::{Mock, MockServer, Respond, ResponseTemplate, matchers::path};

use crate::gateway_test::connected;
use crate::oauth_test::{
    api_oauth, callback, fixture_with_api, mount_api_token, start, vendor_server,
};
use connect_store::test_support::TestDatabase;

/// The versions that open with `initialize`, which the vendor speaks.
const VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
/// The first version whose requests must carry `MCP-Protocol-Version`.
const VERSION_HEADER_FROM: &str = "2025-06-18";
const ENDPOINT: &str = "/v1/users/user-a/mcp/testapp";

/// One SSE event carrying `message`, as the vendor writes it.
fn sse_event(id: Option<u64>, message: &Value) -> String {
    let id = id.map(|id| format!("id: {id}\n")).unwrap_or_default();
    format!("{id}event: message\ndata: {message}\n\n")
}

#[derive(Default)]
struct Sessions {
    /// Session id to its negotiated version, and whether it has ended.
    open: HashMap<String, (String, bool)>,
    requests: Vec<wiremock::Request>,
}

/// A Streamable HTTP MCP server that refuses what a strict one refuses, and
/// records every request it gets.
#[derive(Clone, Default)]
struct StrictVendor {
    sessions: Arc<Mutex<Sessions>>,
    /// Answers requests as `text/event-stream` instead of JSON.
    sse: bool,
    /// Answers GET with 405, as a server without a standalone stream does.
    no_get_stream: bool,
    /// Answers DELETE with 401, as Coda does.
    refuses_delete: bool,
    /// Headers on every answer.
    extra: Vec<(&'static str, &'static str)>,
}

impl StrictVendor {
    async fn mount(&self, vendor: &MockServer) {
        Mock::given(path("/mcp"))
            .respond_with(self.clone())
            .with_priority(1)
            .mount(vendor)
            .await;
    }

    fn requests(&self) -> Vec<wiremock::Request> {
        self.sessions.lock().unwrap().requests.clone()
    }

    /// The recorded POSTs whose JSON-RPC method is `method`.
    fn posts(&self, method: &str) -> Vec<wiremock::Request> {
        self.requests()
            .into_iter()
            .filter(|request| {
                request.method == Method::POST
                    && request
                        .body_json::<Value>()
                        .is_ok_and(|body| body["method"] == method)
            })
            .collect()
    }

    fn answer(&self, status: u16, message: &Value) -> ResponseTemplate {
        let response = ResponseTemplate::new(status);
        if self.sse {
            response.set_body_raw(sse_event(None, message), "text/event-stream")
        } else {
            response.set_body_json(message)
        }
    }

    /// The session a later request names, or the status refusing it.
    fn session(sessions: &Sessions, request: &wiremock::Request) -> Result<String, u16> {
        let Some(id) = request
            .headers
            .get("mcp-session-id")
            .and_then(|id| id.to_str().ok())
        else {
            return Err(400);
        };
        let Some((version, false)) = sessions.open.get(id) else {
            return Err(404);
        };
        if version.as_str() >= VERSION_HEADER_FROM
            && request
                .headers
                .get("mcp-protocol-version")
                .is_none_or(|sent| sent != version.as_str())
        {
            return Err(400);
        }
        Ok(id.to_owned())
    }

    fn respond_to(&self, sessions: &mut Sessions, request: &wiremock::Request) -> ResponseTemplate {
        if request.method == Method::GET {
            if let Err(status) = Self::session(sessions, request) {
                return ResponseTemplate::new(status);
            }
            if self.no_get_stream {
                return ResponseTemplate::new(405);
            }
            let next = request
                .headers
                .get("last-event-id")
                .and_then(|id| id.to_str().ok()?.parse::<u64>().ok())
                .map_or(1, |last| last + 1);
            let message = json!({
                "jsonrpc": "2.0",
                "method": "notifications/message",
                "params": {"level": "info", "data": "stream"},
            });
            return ResponseTemplate::new(200)
                .set_body_raw(sse_event(Some(next), &message), "text/event-stream");
        }
        if request.method == Method::DELETE {
            if self.refuses_delete {
                return ResponseTemplate::new(401)
                    .insert_header("www-authenticate", "Bearer error=\"invalid_token\"");
            }
            return match Self::session(sessions, request) {
                Ok(id) => {
                    if let Some(session) = sessions.open.get_mut(&id) {
                        session.1 = true;
                    }
                    ResponseTemplate::new(200)
                }
                Err(status) => ResponseTemplate::new(status),
            };
        }
        if request.method != Method::POST {
            return ResponseTemplate::new(405);
        }
        let Ok(message) = request.body_json::<Value>() else {
            return ResponseTemplate::new(400).set_body_json(json!({
                "jsonrpc": "2.0",
                "error": {"code": -32700, "message": "Parse error"},
            }));
        };
        let id = message["id"].clone();
        if message["method"] == "initialize" {
            let requested = message["params"]["protocolVersion"].as_str();
            let version = requested
                .filter(|requested| VERSIONS.contains(requested))
                .unwrap_or("2025-11-25");
            let session = format!("vendor-session-{}", sessions.open.len() + 1);
            sessions
                .open
                .insert(session.clone(), (version.to_owned(), false));
            return self
                .answer(
                    200,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "protocolVersion": version,
                            "capabilities": {"tools": {}},
                            "serverInfo": {"name": "strict-vendor", "version": "1.0.0"},
                        },
                    }),
                )
                .insert_header("mcp-session-id", session.as_str());
        }
        if let Err(status) = Self::session(sessions, request) {
            return ResponseTemplate::new(status);
        }
        if id.is_null() {
            return ResponseTemplate::new(202);
        }
        let result = match message["method"].as_str() {
            Some("tools/list") => json!({"tools": [{
                "name": "read",
                "inputSchema": {"type": "object"},
            }]}),
            Some("tools/call") => json!({"content": [{"type": "text", "text": "read"}]}),
            _ => {
                return self.answer(
                    200,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {"code": -32601, "message": "Method not found"},
                    }),
                );
            }
        };
        self.answer(200, &json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }
}

impl Respond for StrictVendor {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
        let mut sessions = self.sessions.lock().unwrap();
        sessions.requests.push(request.clone());
        let mut response = self.respond_to(&mut sessions, request);
        for (name, value) in &self.extra {
            response = response.append_header(*name, *value);
        }
        response
    }
}

/// A customer's request to the gateway, before its body.
fn gateway(method: Method, key: &str) -> axum::http::request::Builder {
    Request::builder()
        .method(method)
        .uri(ENDPOINT)
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header(header::CONTENT_TYPE, "application/json")
}

/// A request inside `session` at `version`.
fn in_session(
    method: Method,
    key: &str,
    session: &str,
    version: &str,
) -> axum::http::request::Builder {
    gateway(method, key)
        .header("mcp-session-id", session)
        .header("mcp-protocol-version", version)
}

fn initialize_body(version: &str) -> Body {
    Body::from(
        json!({
            "jsonrpc": "2.0",
            "id": 0,
            "method": "initialize",
            "params": {
                "protocolVersion": version,
                "capabilities": {},
                "clientInfo": {"name": "conformance", "version": "1.0.0"},
            },
        })
        .to_string(),
    )
}

fn tools_list() -> Body {
    Body::from(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string())
}

async fn send(app: &axum::Router, request: Request<Body>) -> Response {
    app.clone().oneshot(request).await.unwrap()
}

async fn text(response: Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The JSON-RPC message in a JSON or single-event SSE answer.
async fn message(response: Response) -> Value {
    let body = text(response).await;
    let json = body
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .unwrap_or(&body);
    serde_json::from_str(json).unwrap()
}

/// Opens a session at `version`, the way a client does: `initialize`, then
/// `notifications/initialized`. Returns the session the vendor issued.
async fn open_session(app: &axum::Router, key: &str, version: &str) -> String {
    let response = send(
        app,
        gateway(Method::POST, key)
            .body(initialize_body(version))
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let session = response.headers()["mcp-session-id"]
        .to_str()
        .unwrap()
        .to_owned();
    let initialized = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let response = send(
        app,
        in_session(Method::POST, key, &session, version)
            .body(Body::from(initialized.to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    session
}

fn header_of<'a>(request: &'a wiremock::Request, name: &str) -> Option<&'a str> {
    request
        .headers
        .get(name)
        .and_then(|value| value.to_str().ok())
}

#[tokio::test]
async fn an_rmcp_client_initializes_lists_tools_and_closes_through_the_gateway() {
    use rmcp::{
        ServiceExt as _,
        transport::{
            StreamableHttpClientTransport,
            streamable_http_client::StreamableHttpClientTransportConfig,
        },
    };

    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key, _) = connected(database.pool().clone(), &vendor).await;
    let strict = StrictVendor {
        no_get_stream: true,
        ..StrictVendor::default()
    };
    strict.mount(&vendor).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });

    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!("http://{address}{ENDPOINT}"))
            .auth_header(key),
    );
    let client = ().serve(transport).await.unwrap();
    let tools = client.list_all_tools().await.unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "read");
    client.cancel().await.unwrap();

    let initialize = strict.posts("initialize");
    assert_eq!(initialize.len(), 1);
    assert!(header_of(&initialize[0], "mcp-session-id").is_none());
    // rmcp asks for 2026-07-28; the vendor is asked for 2025-11-25.
    assert_eq!(
        initialize[0].body_json::<Value>().unwrap()["params"]["protocolVersion"],
        "2025-11-25"
    );
    for method in ["notifications/initialized", "tools/list"] {
        let requests = strict.posts(method);
        assert_eq!(requests.len(), 1, "{method}");
        assert_eq!(
            header_of(&requests[0], "mcp-session-id"),
            Some("vendor-session-1"),
            "{method}"
        );
        assert_eq!(
            header_of(&requests[0], "mcp-protocol-version"),
            Some("2025-11-25"),
            "{method}"
        );
    }
    // Closing ends the session. (The client's standalone GET stream is
    // spawned and may not have started yet; the session and SSE tests cover GET.)
    let requests = strict.requests();
    assert!(
        requests
            .iter()
            .any(|request| request.method == Method::DELETE
                && header_of(request, "mcp-session-id") == Some("vendor-session-1")
                && header_of(request, "mcp-protocol-version") == Some("2025-11-25")),
        "no DELETE"
    );
    for request in &requests {
        assert_eq!(
            header_of(request, "authorization"),
            Some("Bearer first-token")
        );
    }
}

#[tokio::test]
async fn initialize_reaches_the_vendor_unchanged_at_every_version_with_a_handshake() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key, _) = connected(database.pool().clone(), &vendor).await;
    let strict = StrictVendor::default();
    strict.mount(&vendor).await;
    for version in VERSIONS {
        let response = send(
            &app,
            gateway(Method::POST, &key)
                .header("mcp-protocol-version", version)
                .body(initialize_body(version))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "{version}");
        assert_eq!(
            message(response).await["result"]["protocolVersion"],
            version
        );
    }
    let seen = strict.posts("initialize");
    assert_eq!(seen.len(), VERSIONS.len());
    for (request, version) in seen.iter().zip(VERSIONS) {
        assert_eq!(
            request.body_json::<Value>().unwrap()["params"]["protocolVersion"],
            version
        );
        assert_eq!(header_of(request, "mcp-protocol-version"), Some(version));
    }
}

// Regression: PR 213.
#[tokio::test]
async fn initialize_past_the_handshake_reaches_the_vendor_at_2025_11_25() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key, _) = connected(database.pool().clone(), &vendor).await;
    let strict = StrictVendor::default();
    strict.mount(&vendor).await;
    let with_header = send(
        &app,
        gateway(Method::POST, &key)
            .header("mcp-protocol-version", "2026-07-28")
            .body(initialize_body("2026-07-28"))
            .unwrap(),
    )
    .await;
    assert_eq!(
        message(with_header).await["result"]["protocolVersion"],
        "2025-11-25"
    );
    let without_header = send(
        &app,
        gateway(Method::POST, &key)
            .body(initialize_body("2026-07-28"))
            .unwrap(),
    )
    .await;
    assert_eq!(
        message(without_header).await["result"]["protocolVersion"],
        "2025-11-25"
    );
    let seen = strict.posts("initialize");
    assert_eq!(seen.len(), 2);
    for request in &seen {
        assert_eq!(
            request.body_json::<Value>().unwrap()["params"]["protocolVersion"],
            "2025-11-25"
        );
    }
    assert_eq!(
        header_of(&seen[0], "mcp-protocol-version"),
        Some("2025-11-25")
    );
    assert_eq!(header_of(&seen[1], "mcp-protocol-version"), None);
}

#[tokio::test]
async fn session_id_round_trips_on_post_get_and_delete() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key, _) = connected(database.pool().clone(), &vendor).await;
    let strict = StrictVendor::default();
    strict.mount(&vendor).await;
    let session = open_session(&app, &key, "2025-11-25").await;
    assert_eq!(session, "vendor-session-1");
    let in_session = |method| in_session(method, &key, &session, "2025-11-25");

    let listed = send(&app, in_session(Method::POST).body(tools_list()).unwrap()).await;
    assert_eq!(listed.status(), StatusCode::OK);
    assert_eq!(message(listed).await["result"]["tools"][0]["name"], "read");
    let stream = send(&app, in_session(Method::GET).body(Body::empty()).unwrap()).await;
    assert_eq!(stream.status(), StatusCode::OK);
    let ended = send(
        &app,
        in_session(Method::DELETE).body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(ended.status(), StatusCode::OK);
    let after = send(&app, in_session(Method::POST).body(tools_list()).unwrap()).await;
    assert_eq!(after.status(), StatusCode::NOT_FOUND);

    let requests = strict.requests();
    for method in [Method::POST, Method::GET, Method::DELETE] {
        assert!(
            requests.iter().any(|request| request.method == method
                && header_of(request, "mcp-session-id") == Some("vendor-session-1")),
            "{method}"
        );
    }
}

#[tokio::test]
async fn sse_answers_and_resumed_streams_pass_intact() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key, _) = connected(database.pool().clone(), &vendor).await;
    let strict = StrictVendor {
        sse: true,
        ..StrictVendor::default()
    };
    strict.mount(&vendor).await;
    let session = open_session(&app, &key, "2025-11-25").await;

    let listed = send(
        &app,
        in_session(Method::POST, &key, &session, "2025-11-25")
            .body(tools_list())
            .unwrap(),
    )
    .await;
    assert_eq!(listed.status(), StatusCode::OK);
    assert_eq!(listed.headers()[header::CONTENT_TYPE], "text/event-stream");
    let expected = json!({"jsonrpc": "2.0", "id": 1, "result": {"tools": [{
        "name": "read",
        "inputSchema": {"type": "object"},
    }]}});
    assert_eq!(text(listed).await, sse_event(None, &expected));

    let resumed = send(
        &app,
        in_session(Method::GET, &key, &session, "2025-11-25")
            .header("last-event-id", "7")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resumed.status(), StatusCode::OK);
    assert_eq!(resumed.headers()[header::CONTENT_TYPE], "text/event-stream");
    assert!(text(resumed).await.starts_with("id: 8\n"));
    let get = strict
        .requests()
        .into_iter()
        .find(|request| request.method == Method::GET)
        .unwrap();
    assert_eq!(header_of(&get, "last-event-id"), Some("7"));
}

// Regression: PR 211.
#[tokio::test]
async fn every_mcp_header_and_unknown_headers_pass_both_ways() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key, _) = connected(database.pool().clone(), &vendor).await;
    let strict = StrictVendor {
        extra: vec![
            ("mcp-something", "vendor-says"),
            ("x-future-response", "kept"),
        ],
        ..StrictVendor::default()
    };
    strict.mount(&vendor).await;
    let session = open_session(&app, &key, "2025-11-25").await;
    let call = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {"name": "read", "arguments": {"region": "us"}},
    });
    let response = send(
        &app,
        in_session(Method::POST, &key, &session, "2025-11-25")
            .header("mcp-method", "tools/call")
            .header("mcp-name", "read")
            .header("mcp-param-region", "us")
            .header("x-future-header", "kept")
            .body(Body::from(call.to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["mcp-something"], "vendor-says");
    assert_eq!(response.headers()["x-future-response"], "kept");
    let seen = &strict.posts("tools/call")[0];
    for (name, value) in [
        ("mcp-session-id", session.as_str()),
        ("mcp-protocol-version", "2025-11-25"),
        ("mcp-method", "tools/call"),
        ("mcp-name", "read"),
        ("mcp-param-region", "us"),
        ("x-future-header", "kept"),
    ] {
        assert_eq!(header_of(seen, name), Some(value), "{name}");
    }
}

// Regression: PR 22 (Coda refused requests without a User-Agent).
#[tokio::test]
async fn the_clients_user_agent_passes_and_connects_fills_a_missing_one() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key, _) = connected(database.pool().clone(), &vendor).await;
    let strict = StrictVendor::default();
    strict.mount(&vendor).await;
    send(
        &app,
        gateway(Method::POST, &key)
            .header(header::USER_AGENT, "customer-agent/1.0")
            .body(initialize_body("2025-11-25"))
            .unwrap(),
    )
    .await;
    send(
        &app,
        gateway(Method::POST, &key)
            .body(initialize_body("2025-11-25"))
            .unwrap(),
    )
    .await;
    let seen = strict.posts("initialize");
    assert_eq!(
        header_of(&seen[0], "user-agent"),
        Some("customer-agent/1.0")
    );
    assert_eq!(
        header_of(&seen[1], "user-agent"),
        Some(connect_core::outbound::USER_AGENT)
    );
}

#[tokio::test]
async fn denied_request_headers_never_reach_the_vendor() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key, _) = connected(database.pool().clone(), &vendor).await;
    let strict = StrictVendor::default();
    strict.mount(&vendor).await;
    let denied = [
        ("cookie", "customer-session=1"),
        ("origin", "https://customer.example"),
        ("referer", "https://customer.example/page"),
        ("x-forwarded-for", "192.0.2.1"),
        ("x-forwarded-proto", "https"),
        ("forwarded", "for=192.0.2.1"),
        ("x-real-ip", "192.0.2.1"),
        ("via", "1.1 customer-proxy"),
        ("x-amzn-trace-id", "Root=1-customer"),
        ("cf-connecting-ip", "192.0.2.1"),
        ("x-connect-operator-otp", "123456"),
        ("baggage", "customer=1"),
        ("tracestate", "customer=1"),
        ("accept-encoding", "customer-encoding"),
        ("connection", "x-hop"),
        ("x-hop", "named by connection"),
        ("proxy-authorization", "Basic Y3VzdG9tZXI="),
    ];
    let mut request = gateway(Method::POST, &key);
    for (name, value) in denied {
        request = request.header(name, value);
    }
    let response = send(&app, request.body(initialize_body("2025-11-25")).unwrap()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let session = response.headers()["mcp-session-id"]
        .to_str()
        .unwrap()
        .to_owned();
    send(
        &app,
        in_session(Method::POST, &key, &session, "2025-11-25")
            .body(tools_list())
            .unwrap(),
    )
    .await;

    let requests = strict.requests();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        for (name, value) in denied {
            assert!(
                header_of(request, name).is_none(),
                "{name}: {value} reached the vendor"
            );
        }
        assert_eq!(
            header_of(request, "authorization"),
            Some("Bearer first-token")
        );
        assert_eq!(request.headers.get_all("authorization").iter().count(), 1);
        for (name, value) in &request.headers {
            assert!(
                !value
                    .as_bytes()
                    .windows(key.len())
                    .any(|window| window == key.as_bytes()),
                "the customer key reached the vendor in {name}"
            );
        }
        assert!(
            !request
                .body
                .windows(key.len())
                .any(|window| window == key.as_bytes()),
            "the customer key reached the vendor in a body"
        );
    }
}

#[tokio::test]
async fn denied_response_headers_never_reach_the_client() {
    let database = TestDatabase::new().await;
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key, _) = connected(database.pool().clone(), &vendor).await;
    let denied = [
        ("set-cookie", "vendor-session=1"),
        (
            "www-authenticate",
            "Bearer resource_metadata=\"https://vendor.example\"",
        ),
        ("location", "https://vendor.example/elsewhere"),
        ("alt-svc", "h3=\":443\""),
        ("strict-transport-security", "max-age=1"),
        ("access-control-allow-origin", "*"),
    ];
    let strict = StrictVendor {
        extra: [
            &denied[..],
            &[("retry-after", "7"), ("x-ratelimit-remaining", "0")],
        ]
        .concat(),
        ..StrictVendor::default()
    };
    strict.mount(&vendor).await;
    let response = send(
        &app,
        gateway(Method::POST, &key)
            .body(initialize_body("2025-11-25"))
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let headers = response.headers();
    for (name, value) in denied {
        // Connect sets its own HSTS on every answer; the vendor's never shows.
        if name == "strict-transport-security" {
            assert_ne!(headers[name], value);
        } else {
            assert!(!headers.contains_key(name), "{name} reached the client");
        }
    }
    assert_eq!(headers[header::RETRY_AFTER], "7");
    assert_eq!(headers["x-ratelimit-remaining"], "0");
    assert_eq!(headers["mcp-session-id"], "vendor-session-1");
}

// Regression: PR 65.
#[tokio::test]
async fn an_app_with_mcp_and_api_access_sends_the_mcp_token_to_the_mcp_server() {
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
        .create_customer_with_origins("customer", &["https://customer.example".into()])
        .await
        .unwrap();
    let (_, state) = start(&app, &key, "https://customer.example/done").await;
    let api_consent = callback(&app, &state, "").await;
    let api_state = url::Url::parse(&api_consent)
        .unwrap()
        .query_pairs()
        .find(|(name, _)| name == "state")
        .unwrap()
        .1
        .into_owned();
    let done = callback(&app, &api_state, "").await;
    assert!(done.contains("status=connected"), "{done}");
    let strict = StrictVendor::default();
    strict.mount(&vendor).await;
    let session = open_session(&app, key.as_str(), "2025-11-25").await;
    let listed = send(
        &app,
        in_session(Method::POST, key.as_str(), &session, "2025-11-25")
            .body(tools_list())
            .unwrap(),
    )
    .await;
    assert_eq!(listed.status(), StatusCode::OK);
    let requests = strict.requests();
    assert_eq!(requests.len(), 3);
    for request in &requests {
        assert_eq!(
            header_of(request, "authorization"),
            Some("Bearer first-token")
        );
    }
}

// Regression: PR 211 (a vendor refusing DELETE cost a refresh and a 502).
#[tokio::test]
async fn a_refused_session_end_goes_back_as_is_without_a_refresh() {
    let database = TestDatabase::new().await;
    // No refresh expected: the vendor's token endpoint must not be called.
    let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
    let (app, key, _) = connected(database.pool().clone(), &vendor).await;
    let strict = StrictVendor {
        refuses_delete: true,
        ..StrictVendor::default()
    };
    strict.mount(&vendor).await;
    let session = open_session(&app, &key, "2025-11-25").await;
    let ended = send(
        &app,
        in_session(Method::DELETE, &key, &session, "2025-11-25")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(ended.status(), StatusCode::UNAUTHORIZED);
    let deletes: Vec<_> = strict
        .requests()
        .into_iter()
        .filter(|request| request.method == Method::DELETE)
        .collect();
    assert_eq!(deletes.len(), 1);
    assert_eq!(
        header_of(&deletes[0], "authorization"),
        Some("Bearer first-token")
    );
    vendor.verify().await;
}
