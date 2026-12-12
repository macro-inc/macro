use super::*;
use agent_session_core::model::ReplicaId;
use agent_session_core::ports::{
    NoOpAgentSessionNameGenerator, NoOpRealtime, NoOpTurnObserver, NoopLifecyclePublisher,
};
use agent_session_core::service::AgentSessionServiceImpl;
use agent_session_core::testing::InMemoryAgentSessionRepo;

fn coding_preferences_router() -> Router {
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
    agent_coding_preferences_router(AgentSessionRouterState::new(
        AgentSessionServiceImpl::new(
            repo.clone(),
            agent_fold_core::service::FoldedMessageService::new(repo),
            NoOpRealtime,
            NoOpAgentSessionNameGenerator,
            Arc::new(NoOpTurnObserver),
            Arc::new(NoopLifecyclePublisher),
            ReplicaId::mint(),
        ),
        Arc::new(entity_access_core::ports::NoOpEntityAccessService),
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
            Request::get("/agent-coding-preferences")
                .header(header::AUTHORIZATION, format!("Bearer {caller}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    json_body(response).await
}

#[tokio::test]
async fn coding_preferences_are_off_until_the_caller_sets_them() {
    let router = coding_preferences_router();

    assert_eq!(
        read(&router, OWNER).await,
        serde_json::json!({ "createTasks": false, "openPullRequests": false })
    );

    let write = router
        .clone()
        .oneshot(
            Request::put("/agent-coding-preferences")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {OWNER}"))
                .body(Body::from(
                    r#"{"createTasks":true,"openPullRequests":false}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(write.status(), StatusCode::OK);
    assert_eq!(
        json_body(write).await,
        serde_json::json!({ "createTasks": true, "openPullRequests": false })
    );
    assert_eq!(
        read(&router, OWNER).await,
        serde_json::json!({ "createTasks": true, "openPullRequests": false })
    );

    let replace = router
        .clone()
        .oneshot(
            Request::put("/agent-coding-preferences")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {OWNER}"))
                .body(Body::from(
                    r#"{"createTasks":false,"openPullRequests":true}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(replace.status(), StatusCode::OK);
    assert_eq!(
        read(&router, OWNER).await,
        serde_json::json!({ "createTasks": false, "openPullRequests": true })
    );

    assert_eq!(
        read(&router, "macro|someone-else@example.com").await,
        serde_json::json!({ "createTasks": false, "openPullRequests": false })
    );
}

#[tokio::test]
async fn coding_preferences_require_a_user() {
    let router = coding_preferences_router();

    let read = router
        .clone()
        .oneshot(
            Request::get("/agent-coding-preferences")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(read.status(), StatusCode::UNAUTHORIZED);

    let write = router
        .oneshot(
            Request::put("/agent-coding-preferences")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"createTasks":true,"openPullRequests":true}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(write.status(), StatusCode::UNAUTHORIZED);
}

/// A caller's `MacroUserId` is their email address: the handlers' spans must
/// not carry it (the request span already records the opaque principal id).
#[tokio::test]
async fn coding_preferences_spans_carry_no_email() {
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
    use tracing_subscriber::layer::SubscriberExt as _;

    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let layer = tracing_opentelemetry::layer().with_tracer(provider.tracer("test"));
    // The test runtime runs on this thread alone, so the handlers run under
    // this subscriber.
    let _guard = tracing::subscriber::set_default(tracing_subscriber::registry().with(layer));
    tracing::callsite::rebuild_interest_cache();

    let router = coding_preferences_router();
    read(&router, OWNER).await;
    let write = router
        .clone()
        .oneshot(
            Request::put("/agent-coding-preferences")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {OWNER}"))
                .body(Body::from(
                    r#"{"createTasks":true,"openPullRequests":true}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(write.status(), StatusCode::OK);

    provider.force_flush().expect("flush");
    let spans = exporter.get_finished_spans().expect("finished spans");
    for name in [
        "get_agent_coding_preferences_handler",
        "put_agent_coding_preferences_handler",
    ] {
        let span = spans
            .iter()
            .find(|span| span.name == name)
            .unwrap_or_else(|| {
                panic!(
                    "the {name} span among {:?}",
                    spans.iter().map(|span| &span.name).collect::<Vec<_>>()
                )
            });
        for attribute in &span.attributes {
            let value = attribute.value.as_str();
            assert!(
                !value.contains('@'),
                "{name} records {} = {value}",
                attribute.key
            );
        }
    }
}
