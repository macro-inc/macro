use super::*;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, method, path},
};

#[tokio::test]
async fn asks_the_email_service_to_draft_as_the_owner() {
    let server = MockServer::start().await;
    let thread_id = Uuid::now_v7();
    Mock::given(method("POST"))
        .and(path(format!("/internal/threads/{thread_id}/draft-reply")))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .and(header(
            INTERNAL_MACRO_USER_ID_HEADER,
            "macro|owner@example.com",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "outcome": "skipped",
            "draft_id": null,
            "reason": "ahead_off",
        })))
        .expect(1)
        .mount(&server)
        .await;
    let tracker = TaskTracker::new();
    let ahead = AheadDrafts::new(
        &server.uri(),
        "internal-key",
        tracker.clone(),
        CancellationToken::new(),
    )
    .unwrap();

    ahead.request(
        MacroUserIdStr::try_from_email("owner@example.com").unwrap(),
        thread_id,
    );
    tracker.close();
    tracker.wait().await;
}
