use import::domain::models::ImportSource;

use super::importable_apps;
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use connectors::fake::{FakeConnection, FakeConnectors};
use connectors::inbound::axum_router::{ConnectorsRouterState, connectors_router};
use macro_authorization::{
    INTERNAL_API_KEY_HEADER, InternalAuthConfig, MacroAuthorizationServiceImpl,
    MacroAuthorizationState, NoBotAuthorizer, NoUserApiKeyAuthorizer, NoopMacroAuthJwtValidator,
};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::Value;
use std::sync::Arc;
use tower::ServiceExt as _;

/// ClickUp is imported through its REST API, so a Pipedream ClickUp
/// connection (which provides it) offers Import.
#[tokio::test]
async fn connected_clickup_reports_import_available_through_its_api() {
    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    let (connectors, catalog) = FakeConnectors::new()
        .with_connection(&owner, FakeConnection::app("clickup").named("ClickUp"))
        .build_with_empty_catalog();
    let auth = MacroAuthorizationServiceImpl::new(
        NoopMacroAuthJwtValidator,
        InternalAuthConfig {
            api_key: "internal-test-key".into(),
            default_user_id: Some(owner.to_string()),
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let state = ConnectorsRouterState::new(
        connectors,
        catalog,
        MacroAuthorizationState::new(Arc::new(auth)),
    )
    .with_importable(importable_apps().unwrap());
    let router: Router = connectors_router(state);

    let response = router
        .oneshot(
            Request::get("/connectors")
                .header(INTERNAL_API_KEY_HEADER, "internal-test-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let rows: Vec<Value> = serde_json::from_slice(&body).unwrap();
    let clickup = rows.iter().find(|row| row["key"] == "app/clickup").unwrap();
    assert_eq!(clickup["status"], "connected");
    assert_eq!(clickup["mcp"], true);
    assert_eq!(clickup["api"], true);
    assert_eq!(clickup["importAvailable"], true);
}

/// The connectors listing shows Attio's import under the same key its
/// rollout reads (`ImportSource::rollout_flag`). The web cannot share the
/// constant: its `defineFlag` for the same key is in
/// `apps/web/src/lib/core/constant/featureFlags.ts` (`enableAttioImport`).
/// ClickUp's import is listed for everyone and gated at planning.
#[test]
fn attios_import_is_listed_under_its_rollout_flag() {
    let importable = importable_apps().unwrap();
    let attio = ImportSource::Attio;

    assert_eq!(
        importable.flag(&attio.connector().unwrap()),
        attio.rollout_flag()
    );
    assert_eq!(attio.rollout_flag(), Some("enable-attio-import"));
}
