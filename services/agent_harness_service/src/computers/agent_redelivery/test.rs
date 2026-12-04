use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use hosted_runtimes_core::agent_redelivery::{
    AgentRedeliveries, AgentRedelivery, AgentRedeliveryError, NotRedeliverable,
};
use hosted_runtimes_core::enrollment::EnrollmentGeneration;
use hosted_runtimes_core::ids::ComputerId;
use macro_authorization_core::models::InternalAuthConfig;
use macro_authorization_core::ports::NoBotAuthorizer;
use macro_authorization_core::ports::NoUserApiKeyAuthorizer;
use macro_authorization_core::service::MacroAuthorizationServiceImpl;
use macro_authorization_inbound::MacroAuthorizationState;
use macro_user_id::user_id::MacroUserIdStr;
use tower::ServiceExt as _;

use super::router;

const RUNNING: ComputerId = ComputerId::new_from_uuid(uuid::Uuid::from_u128(
    0x0193_0000_0000_7000_8000_0000_0000_00c1,
));
const STARTING: ComputerId = ComputerId::new_from_uuid(uuid::Uuid::from_u128(
    0x0193_0000_0000_7000_8000_0000_0000_00c2,
));
const ADA: &str = "macro|ada@agents.macro.invalid";
const INTERNAL_KEY: &str = "test-internal-key";

/// Only a session's bearer: "person".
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
        if jwt != "person" {
            return Err(rootcause::Report::new(
                macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
            ));
        }
        Ok(macro_authorization_core::models::ValidatedCredential {
            origin: macro_authorization_core::models::CredentialOrigin::Session,
            identity: macro_authorization_core::models::ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                user_id: "macro|person@example.com".to_owned(),
                fusion_user_id: "test-user".to_owned(),
                permissions: None,
                organization_id: None,
            },
        })
    }
}

/// [`RUNNING`] (Ada's) redelivers; [`STARTING`] is still in its first start;
/// every other computer is missing. Records what reached it.
#[derive(Default)]
struct FakeRedeliveries {
    reached: Mutex<Vec<ComputerId>>,
}

impl AgentRedeliveries for FakeRedeliveries {
    async fn redeliver_agent(
        &self,
        computer_id: ComputerId,
    ) -> Result<AgentRedelivery, AgentRedeliveryError> {
        self.reached.lock().unwrap().push(computer_id);
        match computer_id {
            RUNNING => Ok(AgentRedelivery::new(
                computer_id,
                EnrollmentGeneration::new(2),
                true,
            )),
            STARTING => Err(NotRedeliverable::FirstStart.into()),
            _ => Err(AgentRedeliveryError::NotFound),
        }
    }

    async fn redeliver_agent_of(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<AgentRedelivery, AgentRedeliveryError> {
        if agent.as_ref() != ADA {
            return Err(AgentRedeliveryError::NotFound);
        }
        self.redeliver_agent(RUNNING).await
    }
}

async fn post(
    redeliveries: Arc<FakeRedeliveries>,
    path: &str,
    credential: Option<(&str, &str)>,
) -> (StatusCode, serde_json::Value) {
    let authorization = MacroAuthorizationServiceImpl::new(
        TestIdentity,
        InternalAuthConfig {
            api_key: INTERNAL_KEY.to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let app = router(
        redeliveries,
        MacroAuthorizationState::new(Arc::new(authorization)),
    );
    let mut request = Request::builder().method("POST").uri(path);
    if let Some((header, value)) = credential {
        request = request.header(header, value);
    }
    let response = app
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    (
        status,
        serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null),
    )
}

fn internal() -> Option<(&'static str, &'static str)> {
    Some((
        macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
        INTERNAL_KEY,
    ))
}

#[tokio::test]
async fn an_internal_caller_redelivers_a_running_agents_environment() {
    let redeliveries = Arc::new(FakeRedeliveries::default());

    let (status, body) = post(
        Arc::clone(&redeliveries),
        &format!("/internal/computers/{RUNNING}/agent/redeliver"),
        internal(),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        serde_json::json!({
            "computerId": RUNNING.to_string(),
            "generation": 2,
            "delivered": true,
            "revocation": "pending",
        })
    );
    assert_eq!(*redeliveries.reached.lock().unwrap(), vec![RUNNING]);
}

#[tokio::test]
async fn an_agent_is_redelivered_by_its_account() {
    let redeliveries = Arc::new(FakeRedeliveries::default());

    let (status, body) = post(
        Arc::clone(&redeliveries),
        "/internal/agents/macro%7Cada%40agents.macro.invalid/redeliver",
        internal(),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["computerId"], RUNNING.to_string());
}

/// A person's session or no credential never reaches the redelivery.
#[tokio::test]
async fn only_the_internal_key_redelivers() {
    let redeliveries = Arc::new(FakeRedeliveries::default());
    let path = format!("/internal/computers/{RUNNING}/agent/redeliver");

    let (as_person, _) = post(
        Arc::clone(&redeliveries),
        &path,
        Some(("authorization", "Bearer person")),
    )
    .await;
    let (anonymous, _) = post(Arc::clone(&redeliveries), &path, None).await;

    assert!(as_person.is_client_error(), "{as_person}");
    assert!(anonymous.is_client_error(), "{anonymous}");
    assert!(redeliveries.reached.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_missing_computer_or_agent_is_not_found() {
    let redeliveries = Arc::new(FakeRedeliveries::default());

    let (computer, _) = post(
        Arc::clone(&redeliveries),
        &format!(
            "/internal/computers/{}/agent/redeliver",
            uuid::Uuid::from_u128(9)
        ),
        internal(),
    )
    .await;
    let (agent, _) = post(
        Arc::clone(&redeliveries),
        "/internal/agents/macro%7Cnobody%40agents.macro.invalid/redeliver",
        internal(),
    )
    .await;

    assert_eq!(computer, StatusCode::NOT_FOUND);
    assert_eq!(agent, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_computer_that_cannot_take_its_agent_now_is_a_conflict_with_the_reason() {
    let (status, body) = post(
        Arc::new(FakeRedeliveries::default()),
        &format!("/internal/computers/{STARTING}/agent/redeliver"),
        internal(),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body["message"],
        "the agent's first start is not over; it is handed its environment then"
    );
}
