use super::*;
use axum::body::{Body, to_bytes};
use rootcause::Report;
use serde_json::{Value, json};
use std::{future::Future, pin::Pin, sync::Mutex};
use tower::ServiceExt;
use uuid::Uuid;
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::ValidatedIdentity,
    macro_authorization_core::ports::JwtValidator,
    macro_authorization_core::ports::NoBotAuthorizer,
    macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
    macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER,
};

const USER: &str = "macro|coding-owner@example.com";
const KEY: &str = "coding-test-internal-key";

#[derive(Clone)]
struct UserCredentials;

impl JwtValidator for UserCredentials {
    fn validate_credential(
        &self,
        _: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        Ok(macro_authorization_core::models::ValidatedCredential {
            origin: macro_authorization_core::models::CredentialOrigin::Session,
            identity: ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: USER.into(),
                fusion_user_id: "fusion-owner".into(),
                organization_id: None,
                permissions: None,
            },
        })
    }
}

#[tokio::test]
async fn updates_use_the_authenticated_internal_acting_user() {
    let service = Arc::new(ServiceSpy::default());
    let response = app(service.clone())
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/internal/coding-agents/updates")
                .header(INTERNAL_API_KEY_HEADER, KEY)
                .header(INTERNAL_MACRO_USER_ID_HEADER, USER)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        body(response).await,
        json!({"items":[],"truncated":false,"truncationNotice":null})
    );
    assert_eq!(
        service.seen.lock().unwrap().as_slice(),
        &[json!({"updates_user_id":USER})]
    );

    let denied = app(service.clone())
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/internal/coding-agents/updates")
                .header(INTERNAL_API_KEY_HEADER, KEY)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_ne!(denied.status(), StatusCode::OK);
    assert_eq!(service.seen.lock().unwrap().len(), 1);
}

#[derive(Default)]
struct ServiceSpy {
    seen: Mutex<Vec<Value>>,
    error: Option<CodingAgentError>,
}

impl CodingAgentService for ServiceSpy {
    fn list_updates(
        &self,
        user_id: MacroUserIdStr<'static>,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<agent_session_core::updates::AgentUpdates, CodingAgentError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.seen
                .lock()
                .unwrap()
                .push(json!({"updates_user_id": user_id}));
            Ok(agent_session_core::updates::AgentUpdates {
                items: Vec::new(),
                truncated: false,
                truncation_notice: None,
            })
        })
    }
    fn create(
        &self,
        command: DispatchCodingAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DispatchedCodingAgent, CodingAgentError>> + Send + '_>>
    {
        self.dispatch(command)
    }

    fn list(
        &self,
        user_id: MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<CodingAgent>, CodingAgentError>> + Send + '_>> {
        Box::pin(async move {
            self.seen.lock().unwrap().push(json!({"user_id":user_id}));
            if let Some(error) = &self.error {
                return Err(error.clone());
            }
            Ok(Vec::new())
        })
    }

    fn dispatch(
        &self,
        command: DispatchCodingAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DispatchedCodingAgent, CodingAgentError>> + Send + '_>>
    {
        Box::pin(async move {
            self.seen.lock().unwrap().push(json!(command));
            if let Some(error) = &self.error {
                return Err(error.clone());
            }
            Ok(DispatchedCodingAgent {
                agent_session_id: Uuid::now_v7(),
                agent_id: command.agent_id,
                agent_name: "Coding agent".into(),
            })
        })
    }
}

fn app(service: Arc<ServiceSpy>) -> Router {
    coding_agents_router(CodingAgentsState::new(
        service,
        MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
            UserCredentials,
            InternalAuthConfig {
                api_key: KEY.into(),
                default_user_id: None,
            },
            NoBotAuthorizer,
            NoUserApiKeyAuthorizer,
        ))),
    ))
}

fn command(operation: &str) -> Value {
    match operation {
        "list" => json!({"user_id": USER}),
        _ => json!({"user_id": USER,"agent_id":Uuid::now_v7(),"prompt":"Fix the regression"}),
    }
}

fn request(operation: &str, command: Value, header: Option<(&str, &str)>) -> Request {
    let mut request = Request::builder()
        .method("POST")
        .uri(format!("/internal/coding-agents/{operation}"))
        .header("content-type", "application/json");
    if let Some((name, value)) = header {
        request = request.header(name, value);
    }
    request.body(Body::from(command.to_string())).unwrap()
}

async fn body(response: Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 1024).await.unwrap()).unwrap()
}

#[tokio::test]
async fn internal_credentials_are_required_before_discovery_or_dispatch() {
    let service = Arc::new(ServiceSpy::default());
    for operation in ["list", "dispatch", "create-session"] {
        for (header, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (
                Some((INTERNAL_API_KEY_HEADER, "wrong")),
                StatusCode::UNAUTHORIZED,
            ),
            (
                Some(("authorization", "Bearer user")),
                StatusCode::FORBIDDEN,
            ),
        ] {
            let response = app(service.clone())
                .oneshot(request(operation, command(operation), header))
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
        }
    }
    assert!(service.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_internal_callers_learn_which_methods_a_command_takes() {
    let service = Arc::new(ServiceSpy::default());
    // An unknown command is the outer router's 404, the same for every caller.
    let [unauthorized, forbidden, not_found, not_allowed] = [
        StatusCode::UNAUTHORIZED,
        StatusCode::FORBIDDEN,
        StatusCode::NOT_FOUND,
        StatusCode::METHOD_NOT_ALLOWED,
    ];
    for (method, uri, [none, user, internal]) in [
        (
            "DELETE",
            "/internal/coding-agents/dispatch",
            [unauthorized, forbidden, not_allowed],
        ),
        (
            "POST",
            "/internal/coding-agents/no-such-command",
            [not_found, not_found, not_found],
        ),
    ] {
        for (header, expected) in [
            (None, none),
            (Some(("authorization", "Bearer user")), user),
            (Some((INTERNAL_API_KEY_HEADER, KEY)), internal),
        ] {
            let mut request = Request::builder().method(method).uri(uri);
            if let Some((name, value)) = header {
                request = request.header(name, value);
            }
            let response = app(service.clone())
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected, "{method} {uri} {header:?}");
        }
    }
    assert!(service.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn authenticated_commands_preserve_user_and_task_identity() {
    let service = Arc::new(ServiceSpy::default());
    for operation in ["list", "dispatch", "create-session"] {
        let command = command(operation);
        let response = app(service.clone())
            .oneshot(request(
                operation,
                command.clone(),
                Some((INTERNAL_API_KEY_HEADER, KEY)),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(service.seen.lock().unwrap().last(), Some(&command));
        if operation == "list" {
            assert_eq!(body(response).await, json!({"agents":[]}));
        } else {
            let output = body(response).await;
            assert_eq!(output["agent_id"], command["agent_id"]);
            assert!(output["agent_session_id"].is_string());
        }
    }
}

#[tokio::test]
async fn malformed_identity_and_oversized_tasks_never_reach_the_domain() {
    let service = Arc::new(ServiceSpy::default());
    for operation in ["list", "dispatch", "create-session"] {
        for invalid in [None, Some(json!("invalid-user")), Some(Value::Null)] {
            let mut command = command(operation);
            command.as_object_mut().unwrap().remove("user_id");
            if let Some(invalid) = invalid {
                command["user_id"] = invalid;
            }
            let response = app(service.clone())
                .oneshot(request(
                    operation,
                    command,
                    Some((INTERNAL_API_KEY_HEADER, KEY)),
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            assert_eq!(body(response).await, json!({"code":"invalid_command"}));
        }
    }
    let mut command = command("dispatch");
    command["prompt"] = json!("x".repeat(MAX_COMMAND_BYTES));
    let response = app(service.clone())
        .oneshot(request(
            "dispatch",
            command,
            Some((INTERNAL_API_KEY_HEADER, KEY)),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(service.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn domain_failure_preserves_session_identity_and_sanitized_reason() {
    let error = CodingAgentError::DispatchFailed {
        agent_session_id: Uuid::now_v7(),
        reason: agent_session_core::routines::RoutineSessionError::PromptDeliveryUnknown,
    };
    let service = Arc::new(ServiceSpy {
        error: Some(error.clone()),
        ..Default::default()
    });
    let response = app(service)
        .oneshot(request(
            "dispatch",
            command("dispatch"),
            Some((INTERNAL_API_KEY_HEADER, KEY)),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(body(response).await, json!(error));
}

#[tokio::test]
async fn dispatch_timeout_does_not_invite_automatic_retry() {
    let response = bounded_response(true, Duration::ZERO, std::future::pending()).await;
    assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
    assert_eq!(
        body(response).await,
        json!({"code":"dispatch_delivery_unknown"})
    );
}

#[tokio::test]
async fn the_public_listing_lists_for_the_signed_in_user_only() {
    let service = Arc::new(ServiceSpy::default());
    let response = app(service.clone())
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/coding-agents")
                .header("authorization", "Bearer user")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body(response).await, json!({"agents":[]}));
    assert_eq!(
        service.seen.lock().unwrap().as_slice(),
        &[json!({"user_id":USER})]
    );

    for header in [None, Some((INTERNAL_API_KEY_HEADER, KEY))] {
        let mut request = Request::builder().method("GET").uri("/coding-agents");
        if let Some((name, value)) = header {
            request = request.header(name, value);
        }
        let response = app(service.clone())
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_ne!(response.status(), StatusCode::OK);
    }
    assert_eq!(service.seen.lock().unwrap().len(), 1);
}
