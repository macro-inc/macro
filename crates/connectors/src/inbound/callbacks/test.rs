use super::*;
use crate::domain::catalog::Overlays;
use crate::domain::models::{ConnectorId, ServerUrl};
use crate::domain::service::Connectors;
use crate::domain::sign_in::{ServerAuthorization, ServerSignIns};
use crate::fake::{FakeConnectors, FakeOverlays, pending_consents};
use crate::inbound::test_support::user;
use crate::inbound::{ConnectResult, ConnectorChange};
use axum::body::{Body, to_bytes};
use axum::http::Request;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Mutex;
use tower::ServiceExt as _;

/// Signs `owner` in to whatever server the code names: `code=<url>`.
struct CodeIsServer;

#[async_trait::async_trait]
impl ServerAuthorization for CodeIsServer {
    async fn complete(
        &self,
        code: &str,
        state: &str,
    ) -> Result<(MacroUserIdStr<'static>, ServerUrl), rootcause::Report> {
        if state != "a-state" {
            return Err(rootcause::report!("unknown state"));
        }
        Ok((user("owner"), ServerUrl::parse(code)?))
    }

    /// `a-state` was the owner's sign-in to `https://mcp.example.com/mcp`.
    async fn abandon(
        &self,
        state: &str,
    ) -> Result<Option<(MacroUserIdStr<'static>, ServerUrl)>, rootcause::Report> {
        if state != "a-state" {
            return Ok(None);
        }
        Ok(Some((
            user("owner"),
            ServerUrl::parse("https://mcp.example.com/mcp")?,
        )))
    }

    fn client_metadata(&self) -> serde_json::Value {
        serde_json::json!({"client_id": "https://macro.test/mcp/servers/auth/client-metadata"})
    }
}

/// The callback routes over services where `linear` is connectable, with
/// what each hook heard.
struct Harness {
    router: Router,
    connections: Connectors,
    consents: PendingConsents,
    connected: Arc<Mutex<Vec<ConnectorChange>>>,
    results: Arc<Mutex<Vec<ConnectResult>>>,
}

fn harness() -> Harness {
    let overlays = Overlays::new([(
        ConnectorId::parse("figma").unwrap(),
        ServerUrl::parse("https://mcp.figma.com/mcp").unwrap(),
    )]);
    let sign_ins = ServerSignIns::new(Arc::new(CodeIsServer), FakeOverlays(overlays));
    let connections = FakeConnectors::new().with_catalog_app("linear").build();
    let consents = pending_consents();
    let connected = Arc::new(Mutex::new(Vec::new()));
    let results = Arc::new(Mutex::new(Vec::new()));
    let connected_log = connected.clone();
    let connected_hook: ConnectorHook = Arc::new(move |change| {
        connected_log.lock().unwrap().push(change);
        Box::pin(async {})
    });
    let results_log = results.clone();
    let result_hook: ResultHook = Arc::new(move |result| {
        results_log.lock().unwrap().push(result);
        Box::pin(async {})
    });

    let state = CallbacksState::new(sign_ins, connections.clone(), consents.clone())
        .with_connected_hook(connected_hook)
        .with_result_hook(result_hook);
    Harness {
        router: callbacks_router(state).merge(pipedream_webhook_router(SECRET.to_owned())),
        connections,
        consents,
        connected,
        results,
    }
}

const SECRET: &str = "s3cret";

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
async fn a_finished_sign_in_tells_the_hook_what_was_connected() {
    let harness = harness();

    let (status, body) = get(
        harness.router.clone(),
        "/mcp/servers/auth/callback?code=https%3A%2F%2Fmcp.example.com%2Fmcp&state=a-state",
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "Authorization successful. You can close this tab.");
    assert_eq!(
        *harness.connected.lock().unwrap(),
        [ConnectorChange {
            user: user("owner"),
            key: ConnectorKey::Server(ServerUrl::parse("https://mcp.example.com/mcp").unwrap()),
        }]
    );
    assert_eq!(
        *harness.results.lock().unwrap(),
        [result(
            ConnectorKey::Server(ServerUrl::parse("https://mcp.example.com/mcp").unwrap()),
            ConnectOutcome::Connected,
            None,
        )]
    );
}

#[tokio::test]
async fn signing_in_at_an_overlay_address_connects_the_app() {
    let harness = harness();

    let (status, _) = get(
        harness.router.clone(),
        "/mcp/servers/auth/callback?code=https%3A%2F%2Fmcp.figma.com%2Fmcp&state=a-state",
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let keys: Vec<ConnectorKey> = harness
        .connected
        .lock()
        .unwrap()
        .iter()
        .map(|change| change.key.clone())
        .collect();
    assert_eq!(
        keys,
        [ConnectorKey::App(ConnectorId::parse("figma").unwrap())]
    );
}

#[tokio::test]
async fn a_refused_or_malformed_redirect_is_a_bad_request() {
    let harness = harness();

    let (refused, body) = get(
        harness.router.clone(),
        "/mcp/servers/auth/callback?error=access_denied&error_description=user%20declined&state=a-state",
    )
    .await;
    let (malformed, _) = get(
        harness.router.clone(),
        "/mcp/servers/auth/callback?state=a-state",
    )
    .await;

    assert_eq!(refused, StatusCode::BAD_REQUEST);
    assert!(body.contains("access_denied: user declined"), "{body}");
    assert_eq!(malformed, StatusCode::BAD_REQUEST);
    assert!(harness.connected.lock().unwrap().is_empty());
    assert_eq!(
        *harness.results.lock().unwrap(),
        [result(
            ConnectorKey::Server(ServerUrl::parse("https://mcp.example.com/mcp").unwrap()),
            ConnectOutcome::Rejected,
            Some("access_denied"),
        )]
    );
}

#[tokio::test]
async fn a_provider_error_fails_the_sign_in_it_names_and_no_other() {
    let harness = harness();

    get(
        harness.router.clone(),
        "/mcp/servers/auth/callback?error=server_error&state=a-state",
    )
    .await;
    get(
        harness.router.clone(),
        "/mcp/servers/auth/callback?error=access_denied&state=forged",
    )
    .await;

    assert_eq!(
        *harness.results.lock().unwrap(),
        [result(
            ConnectorKey::Server(ServerUrl::parse("https://mcp.example.com/mcp").unwrap()),
            ConnectOutcome::Failed,
            Some("server_error"),
        )]
    );
}

#[tokio::test]
async fn a_failed_exchange_is_an_error_and_tells_no_hook() {
    let harness = harness();

    let (status, body) = get(
        harness.router.clone(),
        "/mcp/servers/auth/callback?code=https%3A%2F%2Fmcp.example.com%2Fmcp&state=forged",
    )
    .await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!body.contains("unknown state"), "{body}");
    assert!(harness.connected.lock().unwrap().is_empty());
    assert!(harness.results.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_client_metadata_document_is_public() {
    let (status, body) = get(harness().router, "/mcp/servers/auth/client-metadata").await;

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
        harness().router,
        "/pipedream/mcp/connect/callback?status=connected",
    )
    .await;
    let (failed, failure) = get(
        harness().router,
        "/pipedream/mcp/connect/callback?status=error",
    )
    .await;

    assert_eq!(connected, StatusCode::OK);
    assert!(page.contains("Connected."));
    assert_eq!(failed, StatusCode::OK);
    assert!(failure.contains("did not finish"));
}

#[test]
fn the_consent_status_is_traced_only_as_a_fixed_label() {
    assert_eq!(consent_status(Some("connected")), "connected");
    assert_eq!(consent_status(Some("error")), "error");
    assert_eq!(consent_status(Some("alice@example.com")), "other");
    assert_eq!(consent_status(Some("Connected")), "other");
    assert_eq!(consent_status(None), "none");
}

/// The owner's result for `key`.
fn result(key: ConnectorKey, outcome: ConnectOutcome, reason: Option<&str>) -> ConnectResult {
    ConnectResult {
        user: user("owner"),
        key,
        outcome,
        reason: reason.map(str::to_owned),
    }
}

fn linear() -> ConnectorKey {
    ConnectorKey::App(ConnectorId::parse("linear").unwrap())
}

impl Harness {
    /// A consent the owner started to `slug`, as the Connect source starts
    /// one, and the callback URL Connect returns the browser to with `query`.
    async fn consent(&self, slug: &str, query: &str) -> String {
        let pending = self
            .consents
            .begin(&user("owner"), &ConnectorId::parse(slug).unwrap())
            .await
            .unwrap();
        format!(
            "/pipedream/mcp/connect/callback?app_slug={slug}&pending={}&{query}",
            pending.as_str()
        )
    }

    async fn owner_holds(&self, key: &ConnectorKey) -> bool {
        self.connections
            .list(&user("owner"))
            .await
            .unwrap()
            .iter()
            .any(|connector| connector.key() == key)
    }
}

#[tokio::test]
async fn a_connected_consent_is_recorded_and_reported_once() {
    let harness = harness();
    let callback = harness
        .consent("linear", "status=connected&app_id=linear")
        .await;

    let (status, page) = get(harness.router.clone(), &callback).await;

    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Connected."), "{page}");
    assert!(harness.owner_holds(&linear()).await);
    assert_eq!(
        *harness.connected.lock().unwrap(),
        [ConnectorChange {
            user: user("owner"),
            key: linear(),
        }]
    );
    assert_eq!(
        *harness.results.lock().unwrap(),
        [result(linear(), ConnectOutcome::Connected, None)]
    );
}

#[tokio::test]
async fn a_consent_id_is_used_once() {
    let harness = harness();
    let callback = harness.consent("linear", "status=connected").await;

    get(harness.router.clone(), &callback).await;
    let (status, _) = get(harness.router.clone(), &callback).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(harness.connected.lock().unwrap().len(), 1);
    assert_eq!(harness.results.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_unknown_consent_id_records_nothing() {
    let harness = harness();

    let (status, page) = get(
        harness.router.clone(),
        "/pipedream/mcp/connect/callback?app_slug=linear&pending=forged&status=connected",
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Connected."), "{page}");
    assert!(!harness.owner_holds(&linear()).await);
    assert!(harness.connected.lock().unwrap().is_empty());
    assert!(harness.results.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_denied_consent_is_rejected() {
    let harness = harness();
    let callback = harness
        .consent("linear", "status=error&reason=denied")
        .await;

    let (_, page) = get(harness.router.clone(), &callback).await;

    assert!(page.contains("did not finish"), "{page}");
    assert!(!harness.owner_holds(&linear()).await);
    assert!(harness.connected.lock().unwrap().is_empty());
    assert_eq!(
        *harness.results.lock().unwrap(),
        [result(
            linear(),
            ConnectOutcome::Rejected,
            Some("access_denied")
        )]
    );
}

#[tokio::test]
async fn a_consent_errors_reason_is_passed_on_only_as_a_code() {
    let harness = harness();
    let coded = harness
        .consent("linear", "status=error&reason=token_exchange_failed")
        .await;
    let worded = harness
        .consent("linear", "status=error&reason=Something%20broke")
        .await;

    get(harness.router.clone(), &coded).await;
    get(harness.router.clone(), &worded).await;

    assert_eq!(
        *harness.results.lock().unwrap(),
        [
            result(
                linear(),
                ConnectOutcome::Failed,
                Some("token_exchange_failed")
            ),
            result(linear(), ConnectOutcome::Failed, Some("error")),
        ]
    );
}

#[tokio::test]
async fn a_connected_consent_macro_cannot_record_fails() {
    let harness = harness();
    // Nothing serves `notion`, so recording it fails.
    let callback = harness.consent("notion", "status=connected").await;

    let (_, page) = get(harness.router.clone(), &callback).await;

    let notion = ConnectorKey::App(ConnectorId::parse("notion").unwrap());
    assert!(page.contains("did not finish"), "{page}");
    assert!(harness.connected.lock().unwrap().is_empty());
    assert_eq!(
        *harness.results.lock().unwrap(),
        [result(notion, ConnectOutcome::Failed, Some("not_recorded"))]
    );
}

async fn post_webhook(uri: &str) -> StatusCode {
    harness()
        .router
        .oneshot(
            Request::post(uri)
                .header("content-type", "application/json")
                .body(Body::from(r#"{"event":"CONNECTION_SUCCESS"}"#))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn the_webhook_checks_its_secret() {
    assert_eq!(
        post_webhook("/pipedream/mcp/webhook").await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        post_webhook("/pipedream/mcp/webhook?secret=wrong").await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        post_webhook("/pipedream/mcp/webhook?secret=s3cret").await,
        StatusCode::NO_CONTENT
    );
}
