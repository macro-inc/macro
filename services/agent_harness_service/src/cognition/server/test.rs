use super::{connector_events_secret, importable_apps};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::Value;
use std::sync::Arc;
use tower::ServiceExt as _;
use {
    connectors_inbound::axum_router::ConnectorsRouterState,
    connectors_inbound::axum_router::connectors_router,
};
use {connectors_outbound::fake::FakeConnection, connectors_outbound::fake::FakeConnectors};
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::ports::NoBotAuthorizer,
    macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::NoopMacroAuthJwtValidator,
};

/// ClickUp is imported through its REST API, so a ClickUp connection that
/// provides it offers Import.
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

/// `GET /connectors` as `owner` over `connectors`, with the host's importable apps.
async fn listed(owner: &MacroUserIdStr<'static>, connectors: &FakeConnectors) -> Vec<Value> {
    let (connectors, catalog) = connectors.build_with_empty_catalog();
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
    let response = connectors_router(state)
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
    serde_json::from_slice(&body).unwrap()
}

/// Attio's import checks, before staging, that it still reads the account
/// it planned from, so only a connection naming its vendor credential
/// offers Import. One naming none provides the REST API too, but the import
/// would refuse it, so it offers none.
#[tokio::test]
async fn attio_offers_import_only_through_a_connection_that_names_its_account() {
    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    let named = FakeConnectors::new()
        .with_catalog_app("attio")
        .with_connection(&owner, FakeConnection::app("attio").named("Attio"));
    let unnamed = FakeConnectors::new()
        .with_catalog_app("attio")
        .with_connection(
            &owner,
            FakeConnection::app("attio")
                .named("Attio")
                .naming_no_account(),
        );

    for (connectors, offered) in [(named, true), (unnamed, false)] {
        let rows = listed(&owner, &connectors).await;
        let attio = rows.iter().find(|row| row["key"] == "app/attio").unwrap();
        assert_eq!(attio["status"], "connected");
        assert_eq!(attio["api"], true);
        assert_eq!(attio["importAvailable"], offered, "{attio}");
    }
}

/// A process with the connector service must have the secret its events
/// are signed with: without it, startup fails rather than never apply one.
#[test]
fn the_connector_service_needs_its_events_secret() {
    assert!(connector_events_secret(true, None).is_err());
    assert!(connector_events_secret(true, Some("  ")).is_err());
    assert_eq!(
        connector_events_secret(true, Some("secret")).unwrap(),
        Some("secret")
    );
    assert_eq!(connector_events_secret(false, None).unwrap(), None);
    assert_eq!(
        connector_events_secret(false, Some("secret")).unwrap(),
        None
    );
}
