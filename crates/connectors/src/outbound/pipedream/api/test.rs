use super::*;
use axum::{
    Json, Router,
    extract::{Path, Query},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::{any, post},
};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::json;
use std::collections::HashMap;

/// A PDF header, then bytes that are not UTF-8: `text()` would replace them.
const FILE: &[u8] = b"%PDF-1.7\n\xff\xfe\x00\x80\xc3\x28 end";

/// The Connect proxy as Macro calls it: the upstream URL base64url in the
/// path, the user and account in the query, upstream headers prefixed.
async fn proxy(
    Path((project, encoded)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> axum::response::Response {
    assert_eq!(project, "fixture");
    assert_eq!(query["external_user_id"], "macro|caller@example.com");
    assert_eq!(query["account_id"], "apn_fixture");
    assert_eq!(headers["x-pd-proxy-accept"], "*/*");
    let url = String::from_utf8(URL_SAFE_NO_PAD.decode(encoded).unwrap()).unwrap();
    match url.as_str() {
        "https://www.googleapis.com/drive/v3/files/f1?alt=media" => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/pdf")],
            FILE,
        )
            .into_response(),
        "https://www.googleapis.com/drive/v3/files/gone?alt=media" => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": {"code": 404, "message": "File not found"}})),
        )
            .into_response(),
        other => panic!("unexpected upstream URL {other}"),
    }
}

async fn serve() -> (PipedreamClient, tokio::task::JoinHandle<()>) {
    let app = Router::new()
        .route(
            "/v1/oauth/token",
            post(|| async { Json(json!({"access_token":"fixture","expires_in":3600})) }),
        )
        .route("/v1/connect/{project}/proxy/{encoded}", any(proxy));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = PipedreamClient::new(PipedreamConfig {
        client_id: "fixture".into(),
        client_secret: "fixture".into(),
        project_id: "fixture".into(),
        environment: "development".into(),
        allowed_origins: vec![],
        api_url: format!("http://{address}"),
        mcp_url: format!("http://{address}/mcp"),
    })
    .unwrap();
    (client, server)
}

fn connection() -> PipedreamConnection {
    PipedreamConnection {
        user_id: MacroUserIdStr::try_from_email("caller@example.com").unwrap(),
        app_slug: "google_drive".into(),
        server_name: "Google Drive".into(),
        account_id: "apn_fixture".into(),
        enabled: true,
    }
}

fn download(id: &str) -> ApiRequest {
    let mut headers = http::HeaderMap::new();
    headers.insert(http::header::ACCEPT, "*/*".parse().unwrap());
    ApiRequest {
        method: http::Method::GET,
        url: format!("https://www.googleapis.com/drive/v3/files/{id}?alt=media"),
        headers,
        body: None,
    }
}

#[tokio::test]
async fn bytes_proxy_keeps_a_binary_body_byte_for_byte() {
    let (client, server) = serve().await;

    let response = client
        .proxy_bytes(&connection(), download("f1"), 1024)
        .await
        .unwrap();

    assert_eq!(response.status, http::StatusCode::OK);
    assert_eq!(response.headers["content-type"], "application/pdf");
    assert_eq!(response.body, FILE);
    server.abort();
}

#[tokio::test]
async fn bytes_proxy_stops_reading_a_body_longer_than_its_limit() {
    let (client, server) = serve().await;

    let response = client
        .proxy_bytes(&connection(), download("f1"), FILE.len() as u64 - 1)
        .await
        .unwrap();

    assert_eq!(response.status, http::StatusCode::OK);
    assert!(response.over_limit);
    assert!(response.body.is_empty());
    server.abort();
}

#[tokio::test]
async fn text_proxy_still_decodes_the_body_as_text() {
    let (client, server) = serve().await;

    let response = client.proxy(&connection(), download("f1")).await.unwrap();

    assert_eq!(response.status, http::StatusCode::OK);
    assert_eq!(response.body, String::from_utf8_lossy(FILE));
    assert_ne!(response.body.as_bytes(), FILE);
    server.abort();
}

#[tokio::test]
async fn bytes_proxy_returns_an_app_error_as_a_response() {
    let (client, server) = serve().await;

    let response = client
        .proxy_bytes(&connection(), download("gone"), 1024)
        .await
        .unwrap();

    assert_eq!(response.status, http::StatusCode::NOT_FOUND);
    let body: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(body["error"]["code"], 404);
    server.abort();
}
