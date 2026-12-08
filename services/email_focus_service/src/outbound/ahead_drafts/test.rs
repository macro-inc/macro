use super::*;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_string, header, method, path},
};

#[tokio::test]
async fn asks_the_email_service_to_draft_as_the_owner() {
    let server = MockServer::start().await;
    let thread_id = Uuid::now_v7();
    Mock::given(method("POST"))
        .and(path(format!("/internal/threads/{thread_id}/draft-reply")))
        .and(body_string(""))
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
        AheadRollout::Everyone,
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

#[tokio::test]
async fn drops_a_request_while_too_many_wait() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "outcome": "created", "reason": null }))
                .set_delay(Duration::from_millis(200)),
        )
        .expect(1)
        .mount(&server)
        .await;
    let tracker = TaskTracker::new();
    let ahead = AheadDrafts::with_pending_limit(
        &server.uri(),
        "internal-key",
        AheadRollout::Everyone,
        tracker.clone(),
        CancellationToken::new(),
        1,
    )
    .unwrap();
    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();

    ahead.request(owner.clone(), Uuid::now_v7());
    ahead.request(owner, Uuid::now_v7());
    tracker.close();
    tracker.wait().await;
}

#[tokio::test]
async fn asks_only_for_owners_with_draft_reply() {
    let posthog = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/flags/definitions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"flags": [{
                "key": DRAFT_REPLY_FLAG, "active": true,
                "filters": {"groups": [{"properties": [
                    {"key": "email", "type": "person", "operator": "icontains", "value": "@acme.example"},
                ], "rollout_percentage": 100}]},
            }]})),
        )
        .mount(&posthog)
        .await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header(
            INTERNAL_MACRO_USER_ID_HEADER,
            "macro|ada@acme.example",
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "outcome": "created", "reason": null })),
        )
        .expect(1)
        .mount(&server)
        .await;
    let flags = PostHogLocalFeatureFlags::new(
        &posthog.uri(),
        "test-project-key",
        "test-secret-key".to_owned(),
        &[DRAFT_REPLY_FLAG],
        Duration::from_secs(2),
        macro_env::Environment::Production,
    )
    .unwrap();
    let tracker = TaskTracker::new();
    let ahead = AheadDrafts::new(
        &server.uri(),
        "internal-key",
        AheadRollout::Flagged(flags),
        tracker.clone(),
        CancellationToken::new(),
    )
    .unwrap();

    ahead.request(
        MacroUserIdStr::try_from_email("ada@acme.example").unwrap(),
        Uuid::now_v7(),
    );
    ahead.request(
        MacroUserIdStr::try_from_email("owner@example.com").unwrap(),
        Uuid::now_v7(),
    );
    tracker.close();
    tracker.wait().await;

    // Only Ada's: the owner without the flag sent nothing at all.
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}
