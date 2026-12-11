use super::*;
use crate::ConnectorChange;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use integration_catalog::fake::FakeConnectors;
use std::sync::Mutex;
use tower::ServiceExt as _;

// A finished sign-in reaching the hook needs a source that started the flow;
// the service tests cover finishing, and the e2e run covers the route.

fn router(connected: &Arc<Mutex<Vec<ConnectorChange>>>) -> Router {
    let log = connected.clone();
    let hook: ConnectorHook = Arc::new(move |change| {
        log.lock().unwrap().push(change);
        Box::pin(async {})
    });
    let metadata =
        serde_json::json!({"client_id": "https://macro.test/mcp/servers/auth/client-metadata"});

    callbacks_router(
        CallbacksState::new(Arc::new(FakeConnectors::new().build()), metadata)
            .with_connected_hook(hook),
    )
}

async fn get(router: Router, uri: &str) -> (StatusCode, String) {
    let response = router
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn a_refused_or_malformed_redirect_is_a_bad_request() {
    let connected = Arc::new(Mutex::new(Vec::new()));

    let (refused, body) = get(
        router(&connected),
        "/mcp/servers/auth/callback?error=access_denied&error_description=user%20declined&state=a-state",
    )
    .await;
    let (malformed, _) = get(
        router(&connected),
        "/mcp/servers/auth/callback?state=a-state",
    )
    .await;

    assert_eq!(refused, StatusCode::BAD_REQUEST);
    assert!(body.contains("access_denied: user declined"), "{body}");
    assert_eq!(malformed, StatusCode::BAD_REQUEST);
    assert!(connected.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_state_no_source_started_is_an_error_and_tells_no_hook() {
    let connected = Arc::new(Mutex::new(Vec::new()));

    let (status, body) = get(
        router(&connected),
        "/mcp/servers/auth/callback?code=https%3A%2F%2Fmcp.example.com%2Fmcp&state=forged",
    )
    .await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!body.contains("unknown state"), "{body}");
    assert!(connected.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_client_metadata_document_is_public() {
    let (status, body) = get(router(&Arc::default()), "/mcp/servers/auth/client-metadata").await;

    assert_eq!(status, StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        body["client_id"],
        "https://macro.test/mcp/servers/auth/client-metadata"
    );
}

#[tokio::test]
async fn the_consent_page_says_whether_it_connected() {
    let (connected, page) = get(
        router(&Arc::default()),
        "/pipedream/mcp/connect/callback?status=connected",
    )
    .await;
    let (failed, failure) = get(
        router(&Arc::default()),
        "/pipedream/mcp/connect/callback?status=error",
    )
    .await;

    assert_eq!(connected, StatusCode::OK);
    assert!(page.contains("Connected."));
    assert_eq!(failed, StatusCode::OK);
    assert!(failure.contains("did not finish"));
}
