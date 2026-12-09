use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use chrono::{DateTime, Utc};
use hosted_runtimes_core::service::ComputerError;
use macro_user_id::user_id::MacroUserIdStr;
use tower::ServiceExt as _;
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::ports::NoBotAuthorizer,
    macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
};

use super::{NextWakes, router};

/// "agent" signs in as an agent teammate with a Macro computer, "person"
/// as someone without one.
#[derive(Clone)]
struct TestIdentity;

impl macro_authorization_core::ports::JwtValidator for TestIdentity {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        let user_id = match jwt {
            "agent" => "macro|ada@example.com",
            "person" => "macro|person@example.com",
            _ => {
                return Err(rootcause::Report::new(
                    macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
                ));
            }
        };
        Ok(macro_authorization_core::models::ValidatedCredential {
            origin: macro_authorization_core::models::CredentialOrigin::Session,
            identity: macro_authorization_core::models::ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: user_id.to_owned(),
                fusion_user_id: "test-user".to_owned(),
                permissions: None,
                organization_id: None,
            },
        })
    }
}

/// Records each next wake; only Ada runs on a Macro computer.
#[derive(Default)]
struct FakeWakes {
    recorded: Mutex<Vec<(String, Option<DateTime<Utc>>)>>,
}

impl NextWakes for FakeWakes {
    async fn set_agent_next_wake(
        &self,
        agent: &MacroUserIdStr<'static>,
        at: Option<DateTime<Utc>>,
    ) -> Result<bool, ComputerError> {
        if agent.as_ref() != "macro|ada@example.com" {
            return Ok(false);
        }
        self.recorded
            .lock()
            .unwrap()
            .push((agent.as_ref().to_owned(), at));
        Ok(true)
    }
}

async fn put(wakes: Arc<FakeWakes>, bearer: Option<&str>, body: &str) -> (StatusCode, String) {
    let authorization = MacroAuthorizationServiceImpl::new(
        TestIdentity,
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let app = router(wakes, MacroAuthorizationState::new(Arc::new(authorization)));
    let mut request = Request::builder()
        .method("PUT")
        .uri("/computers/agents/me/next-wake")
        .header("content-type", "application/json");
    if let Some(bearer) = bearer {
        request = request.header("authorization", format!("Bearer {bearer}"));
    }
    let response = app
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn an_agent_records_its_own_next_wake_and_clears_it() {
    let wakes = Arc::new(FakeWakes::default());
    let (status, body) = put(
        Arc::clone(&wakes),
        Some("agent"),
        r#"{"at":"2026-12-02T09:00:00Z"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, r#"{"recorded":true}"#);
    let (status, _) = put(Arc::clone(&wakes), Some("agent"), r#"{"at":null}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        *wakes.recorded.lock().unwrap(),
        vec![
            (
                "macro|ada@example.com".to_owned(),
                Some("2026-12-02T09:00:00Z".parse().unwrap())
            ),
            ("macro|ada@example.com".to_owned(), None),
        ]
    );
}

#[tokio::test]
async fn someone_without_a_macro_computer_records_nothing_and_strangers_are_refused() {
    let wakes = Arc::new(FakeWakes::default());
    let (status, body) = put(
        Arc::clone(&wakes),
        Some("person"),
        r#"{"at":"2026-12-02T09:00:00Z"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, r#"{"recorded":false}"#);
    let (status, _) = put(Arc::clone(&wakes), None, r#"{"at":null}"#).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = put(Arc::clone(&wakes), Some("agent"), r#"{"at":"soon"}"#).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(wakes.recorded.lock().unwrap().is_empty());
}
