use super::*;
use crate::guarded_http::{AddressPolicy, McpHttp};
use crate::mcp_servers::models::MacroUserIdStr;
use axum::{Router, routing::post};
use macro_user_id::cowlike::CowLike;
use tokio::sync::Notify;

/// A store the unauthenticated connect path never touches.
struct UntouchedStore;

impl McpServerStore for UntouchedStore {
    type Err = anyhow::Error;

    async fn save(&self, _record: &McpServerRecord) -> Result<(), Self::Err> {
        unreachable!()
    }

    async fn load(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _server_url: &str,
    ) -> Result<Option<McpServerRecord>, Self::Err> {
        unreachable!()
    }

    async fn delete(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _server_url: &str,
    ) -> Result<(), Self::Err> {
        unreachable!()
    }

    async fn list(
        &self,
        _user_id: &MacroUserIdStr<'static>,
    ) -> Result<Vec<McpServerRecord>, Self::Err> {
        unreachable!()
    }
}

/// A server that accepts the initialize request and never answers it gives
/// up after the handshake deadline instead of holding the connect forever.
#[tokio::test]
async fn a_server_that_never_answers_initialize_times_out() {
    let received = Arc::new(Notify::new());
    let router = Router::new().route(
        "/mcp",
        post({
            let received = Arc::clone(&received);
            move || async move {
                received.notify_one();
                std::future::pending::<()>().await
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let record = McpServerRecord {
        icon_url: None,
        user_id: MacroUserIdStr::parse_from_str("macro|owner@example.com")
            .unwrap()
            .into_owned(),
        url: format!("http://127.0.0.1:{port}/mcp"),
        server_name: "Stalled".to_owned(),
        credentials: None,
        static_auth: None,
        enabled: true,
    };
    let http = McpHttp::new(AddressPolicy::AnyAddress).unwrap();
    let connect =
        tokio::spawn(async move { record.connect(&http, Arc::new(UntouchedStore)).await });

    // Only once the server holds the request does the clock jump ahead, so
    // the deadline fires mid-handshake rather than before the request lands.
    received.notified().await;
    tokio::time::pause();

    let error = connect.await.unwrap().unwrap_err();
    let timed_out = error
        .downcast_ref::<HandshakeTimedOut>()
        .unwrap_or_else(|| panic!("expected a handshake timeout, got {error:?}"));
    assert_eq!(timed_out.0, HANDSHAKE_TIMEOUT);
}

/// Dialing a server with static API-key auth sends the configured Bearer or
/// custom header on MCP initialize and list_tools requests without touching
/// OAuth discovery.
#[tokio::test]
async fn static_api_key_sends_configured_auth_header_on_mcp_requests() {
    use axum::http::{HeaderMap, StatusCode};
    use std::sync::Mutex;

    for (header_name, expected_header, expected_value) in [
        (None, "authorization", "Bearer sk_live_secret"),
        (Some("X-API-Key"), "x-api-key", "sk_live_secret"),
    ] {
        let seen_headers: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let expected_hdr = expected_header.to_owned();
        let router = Router::new().route(
            "/mcp",
            post({
                let seen_headers = Arc::clone(&seen_headers);
                move |headers: HeaderMap, body: String| {
                    let seen_headers = Arc::clone(&seen_headers);
                    let expected_hdr = expected_hdr.clone();
                    async move {
                        if let Some(val) = headers.get(&expected_hdr).and_then(|v| v.to_str().ok())
                        {
                            seen_headers.lock().unwrap().push(val.to_owned());
                        }
                        let msg: serde_json::Value = serde_json::from_str(&body).unwrap();
                        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
                        let id = msg.get("id").cloned();
                        if method == "initialize" {
                            let response = serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "protocolVersion": "2025-03-26",
                                    "capabilities": { "tools": {} },
                                    "serverInfo": { "name": "test-static", "version": "1.0.0" }
                                }
                            });
                            return (
                                StatusCode::OK,
                                [("content-type", "application/json")],
                                response.to_string(),
                            );
                        }
                        if method == "tools/list" {
                            let response = serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "tools": [{
                                        "name": "ping",
                                        "description": "Ping",
                                        "inputSchema": { "type": "object", "properties": {} }
                                    }]
                                }
                            });
                            return (
                                StatusCode::OK,
                                [("content-type", "application/json")],
                                response.to_string(),
                            );
                        }
                        (
                            StatusCode::ACCEPTED,
                            [("content-type", "application/json")],
                            String::new(),
                        )
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

        let raw_input = if header_name.is_none() {
            "Bearer sk_live_secret"
        } else {
            "sk_live_secret"
        };
        let static_auth = StaticServerAuth::new(raw_input, header_name).unwrap();
        let record = McpServerRecord {
            icon_url: None,
            user_id: MacroUserIdStr::parse_from_str("macro|owner@example.com")
                .unwrap()
                .into_owned(),
            url: format!("http://127.0.0.1:{port}/mcp"),
            server_name: "Static".to_owned(),
            credentials: None,
            static_auth: Some(static_auth),
            enabled: true,
        };
        let http = McpHttp::new(AddressPolicy::AnyAddress).unwrap();
        let server = record
            .connect(&http, Arc::new(UntouchedStore))
            .await
            .unwrap();
        let tools = server.list_all_tools().await.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "ping");

        let recorded = seen_headers.lock().unwrap().clone();
        assert!(
            recorded.len() >= 2,
            "expected auth header on initialize + list_tools, got {recorded:?}"
        );
        assert!(
            recorded.iter().all(|value| value == expected_value),
            "expected {expected_header}: {expected_value}, got {recorded:?}"
        );
    }
}
