use super::*;
use agent_session_core::model::ReplicaId;
use agent_session_core::ports::{
    NoOpAgentSessionNameGenerator, NoOpRealtime, NoOpTurnObserver, NoopLifecyclePublisher,
};
use agent_session_core::service::AgentSessionServiceImpl;
use crate::axum_router::agent_defaults::agent_defaults_router;
use agent_session_core::testing::InMemoryAgentSessionRepo;

fn defaults_router() -> Router {
    let repo = InMemoryAgentSessionRepo::new();
    let auth = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator,
        InternalAuthConfig {
            api_key: "test-internal-key".into(),
            default_user_id: None,
        },
        SelfBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    agent_defaults_router(AgentSessionRouterState::new(
        AgentSessionServiceImpl::new(
            repo.clone(),
            agent_fold::domain::service::FoldedMessageService::new(repo),
            NoOpRealtime,
            NoOpAgentSessionNameGenerator,
            Arc::new(NoOpTurnObserver),
            Arc::new(NoopLifecyclePublisher),
            ReplicaId::mint(),
        ),
        Arc::new(entity_access::domain::ports::NoOpEntityAccessService),
        MacroAuthorizationState::new(Arc::new(auth)),
    ))
}

async fn json_body(response: Response) -> serde_json::Value {
    let body = axum::body::to_bytes(response.into_body(), 8192)
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}

async fn read(router: &Router, caller: &str) -> serde_json::Value {
    let response = router
        .clone()
        .oneshot(
            Request::get("/agent-defaults")
                .header(header::AUTHORIZATION, format!("Bearer {caller}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    json_body(response).await
}

async fn write(router: &Router, caller: &str, body: &'static str) -> Response {
    router
        .clone()
        .oneshot(
            Request::put("/agent-defaults")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {caller}"))
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn defaults_are_unset_until_the_caller_saves_them_and_stay_theirs() {
    let router = defaults_router();

    assert_eq!(
        read(&router, OWNER).await,
        serde_json::json!({ "chat": null, "code": null })
    );

    let saved = write(
        &router,
        OWNER,
        r#"{"chat":{"agentId":"macro","model":"anthropic/claude-opus-5-5"},"code":{"agentId":"7d2f1c3a-1e4b-4a8f-9c6d-5b3e2a1f0c9d","model":null}}"#,
    )
    .await;
    assert_eq!(saved.status(), StatusCode::OK);
    let expected = serde_json::json!({
        "chat": { "agentId": "macro", "model": "anthropic/claude-opus-5-5" },
        "code": { "agentId": "7d2f1c3a-1e4b-4a8f-9c6d-5b3e2a1f0c9d", "model": null },
    });
    assert_eq!(json_body(saved).await, expected);
    assert_eq!(read(&router, OWNER).await, expected);

    assert_eq!(
        read(&router, "macro|someone-else@example.com").await,
        serde_json::json!({ "chat": null, "code": null })
    );
}

#[tokio::test]
async fn rejects_a_blank_agent_without_changing_the_saved_defaults() {
    let router = defaults_router();
    let saved = write(
        &router,
        OWNER,
        r#"{"chat":{"agentId":"macro","model":null},"code":null}"#,
    )
    .await;
    assert_eq!(saved.status(), StatusCode::OK);

    let rejected = write(
        &router,
        OWNER,
        r#"{"chat":{"agentId":" ","model":null},"code":null}"#,
    )
    .await;
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        read(&router, OWNER).await,
        serde_json::json!({ "chat": { "agentId": "macro", "model": null }, "code": null })
    );
}

#[tokio::test]
async fn defaults_require_a_user() {
    let router = defaults_router();
    let read = router
        .clone()
        .oneshot(Request::get("/agent-defaults").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(read.status(), StatusCode::UNAUTHORIZED);
}
