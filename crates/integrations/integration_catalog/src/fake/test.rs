use super::*;
use integrations_core::models::{ApiRequest, ApiResponse};
use integrations_core::service::ApiConnectionsService;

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
        .connection(
            &owner,
            &app("google_drive"),
            integrations_core::served::Actor::User,
        )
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
        .connection(
            &owner,
            &app("google_drive"),
            integrations_core::served::Actor::User,
        )
        .await
        .unwrap()
        .unwrap();

    let answer = connectors
        .call(&handle, get("https://example.test/list"))
        .await;

    assert!(answer.is_err());
}
