use super::*;
use connectors_core::models::{ApiRequest, ApiResponse};
use connectors_core::service::ApiConnectionsService;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

fn get(url: &str) -> ApiRequest {
    ApiRequest {
        method: http::Method::GET,
        url: url.to_owned(),
        headers: http::HeaderMap::new(),
        body: None,
    }
}

#[tokio::test]
async fn text_and_byte_answers_share_one_queue_in_order() {
    let owner = user();
    let pdf = vec![0x25, 0x50, 0x44, 0x46, 0xff, 0x00];
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &owner,
            FakeConnection::app("google_drive").answering_in_turn([
                ApiBytesResponse::from(ApiResponse {
                    status: http::StatusCode::OK,
                    headers: http::HeaderMap::new(),
                    body: r#"{"files":[]}"#.to_owned(),
                }),
                ApiBytesResponse {
                    status: http::StatusCode::OK,
                    headers: http::HeaderMap::new(),
                    body: pdf.clone(),
                    over_limit: false,
                },
            ]),
        );
    let connectors = fake.build();
    let handle = connectors
        .connection(&owner, &app("google_drive"))
        .await
        .unwrap()
        .unwrap();

    let listing = connectors
        .call(&handle, get("https://example.test/list"))
        .await
        .unwrap();
    let download = connectors
        .call_bytes(&handle, get("https://example.test/download"), 1024)
        .await
        .unwrap();

    assert_eq!(listing.body, r#"{"files":[]}"#);
    assert_eq!(download.body, pdf);
    let urls: Vec<_> = fake.api_calls().into_iter().map(|call| call.url).collect();
    assert_eq!(
        urls,
        ["https://example.test/list", "https://example.test/download"]
    );
}

#[tokio::test]
async fn a_text_call_refuses_a_non_utf8_answer() {
    let owner = user();
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &owner,
            FakeConnection::app("google_drive").answering_in_turn([ApiBytesResponse {
                status: http::StatusCode::OK,
                headers: http::HeaderMap::new(),
                body: vec![0xff, 0xfe],
                over_limit: false,
            }]),
        );
    let connectors = fake.build();
    let handle = connectors
        .connection(&owner, &app("google_drive"))
        .await
        .unwrap()
        .unwrap();

    let answer = connectors
        .call(&handle, get("https://example.test/list"))
        .await;

    assert!(answer.is_err());
}

/// An importer can tell "connect it" from "not available": only an app the
/// connector service lists with API access, for a user on the rollout,
/// provides an API, whether or not they have connected it.
#[tokio::test]
async fn provides_api_is_the_catalogs_api_listing_for_the_users_rollout() {
    let owner = user();
    let off = MacroUserIdStr::try_from_email("off@example.com").unwrap();
    let connectors = FakeConnectors::new()
        .with_service_app("slack", true)
        .with_service_app("attio", false)
        .with_connector_service_off(&off)
        .build();

    assert!(
        connectors
            .provides_api(&owner, &app("slack"))
            .await
            .unwrap()
    );
    assert!(
        !connectors
            .provides_api(&owner, &app("attio"))
            .await
            .unwrap()
    );
    assert!(
        !connectors
            .provides_api(&owner, &app("asana"))
            .await
            .unwrap()
    );
    assert!(!connectors.provides_api(&off, &app("slack")).await.unwrap());
}

/// The listing carries the account a connection is signed in to, where its
/// source knows it, through the rules like the rest of the connection.
#[tokio::test]
async fn the_listing_carries_the_connections_account_label() {
    use connectors_core::service::ConnectionManagementService;

    let owner = user();
    let connectors = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_catalog_app("notion")
        .with_connection(
            &owner,
            FakeConnection::app("linear").labelled("someone@example.com"),
        )
        .with_connection(&owner, FakeConnection::app("notion"))
        .build();

    let listed = connectors.list(&owner).await.unwrap();
    let label = |slug: &str| {
        listed
            .iter()
            .find(|connector| connector.key().to_string() == slug)
            .map(|connector| connector.account_label().map(str::to_owned))
    };

    assert_eq!(
        label("linear"),
        Some(Some("someone@example.com".to_owned()))
    );
    assert_eq!(label("notion"), Some(None));
}
