use super::*;
use crate::domain::session_status::{SessionWorkStatus, WorkStatus, WorkStatusReport};
use agent_correlation::context::{Attribution, scope_attribution};

type BoxFuture<'a, T> = std::pin::Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Records every report it accepts.
#[derive(Default)]
struct RecordingStatus {
    reports: Mutex<Vec<(AgentSessionId, WorkStatus)>>,
}

impl SessionWorkStatus for RecordingStatus {
    fn append_status<'a>(
        &'a self,
        session: AgentSessionId,
        status: WorkStatus,
    ) -> BoxFuture<'a, crate::domain::error::Result<WorkStatusReport>> {
        self.reports.lock().unwrap().push((session, status));
        Box::pin(async move {
            Ok(WorkStatusReport {
                status,
                at: "2026-12-04T12:00:00Z".parse().unwrap(),
            })
        })
    }
}

fn work_status_router(status: Arc<RecordingStatus>) -> Router {
    let auth = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator,
        InternalAuthConfig {
            api_key: "test-internal-key".into(),
            default_user_id: None,
        },
        SelfBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    crate::inbound::axum_router::work_status::agent_session_work_status_router(
        AgentSessionRouterState::new(
            status as Arc<dyn SessionWorkStatus>,
            Arc::new(entity_access::domain::ports::NoOpEntityAccessService),
            MacroAuthorizationState::new(Arc::new(auth)),
        ),
    )
}

const SESSION: &str = "0197d5c4-0000-7000-8000-000000000001";
const OTHER_SESSION: &str = "0197d5c4-0000-7000-8000-000000000002";

/// Report `done` for `SESSION` as `OWNER`, from a code execution of `correlated` if any.
async fn report(router: &Router, correlated: Option<&str>) -> Response {
    let request = router.clone().oneshot(
        Request::post(format!("/{SESSION}/work-status"))
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, format!("Bearer {OWNER}"))
            .body(Body::from(r#"{"status":"done"}"#))
            .unwrap(),
    );
    let attribution = Attribution {
        session_id: correlated.map(|id| Uuid::parse_str(id).unwrap()),
        program: correlated.is_some(),
        ..Attribution::default()
    };
    scope_attribution(attribution, request).await.unwrap()
}

#[tokio::test]
async fn only_the_sessions_own_code_execution_reports_its_work_status() {
    let status = Arc::new(RecordingStatus::default());
    let router = work_status_router(status.clone());

    // A person's token, with no code execution behind it, and another session's
    // code execution are both refused before anything is written.
    for correlated in [None, Some(OTHER_SESSION)] {
        let response = report(&router, correlated).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{correlated:?}");
    }
    assert!(status.reports.lock().unwrap().is_empty());

    let response = report(&router, Some(SESSION)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 8192)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({"status": "done", "at": "2026-12-04T12:00:00Z"})
    );
    assert_eq!(
        *status.reports.lock().unwrap(),
        vec![(
            AgentSessionId::new_from_uuid(Uuid::parse_str(SESSION).unwrap()),
            WorkStatus::Done
        )]
    );
}
