//! `POST /internal/admin` over a recording area: every command round-trips
//! through JSON and reaches its area, only an internal caller is served, and
//! errors keep their status.

use std::sync::Mutex;

use axum::body::Body;
use axum::http::{Request, header};
use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::runtime_admin::{
    RuntimeChoice, RuntimeCommand, RuntimeCommandKind, RuntimeOutcome,
};
use macro_authorization::{
    InternalIdentityClaims, MacroAuthorizationError, UserContextFromJwt, ValidatedCredential,
};
use model_user::UserContext;
use rootcause::Report;
use semver::Version;
use strum::IntoEnumIterator;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::domain::AdminCommandKind;

const INTERNAL_KEY: &str = "internal-key";

/// Admits the internal key only.
#[derive(Clone, Default)]
struct FakeAuthorization;

impl MacroAuthorizationService for FakeAuthorization {
    async fn authorize(&self, _jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.authorize(jwt).await.map(ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        key: &str,
        _: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if key == INTERNAL_KEY {
            return Ok(None);
        }
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

/// Records each runtime command; answers with `answer`.
struct RecordingRuntime {
    received: Mutex<Vec<RuntimeCommand>>,
    answer: Result<RuntimeOutcome, AdminError>,
}

impl RuntimeArea for Arc<RecordingRuntime> {
    async fn run(&self, command: RuntimeCommand) -> Result<RuntimeOutcome, AdminError> {
        self.received.lock().unwrap().push(command);
        self.answer.clone()
    }
}

fn recording(answer: Result<RuntimeOutcome, AdminError>) -> (Arc<RecordingRuntime>, Router) {
    let runtime = Arc::new(RecordingRuntime {
        received: Mutex::new(Vec::new()),
        answer,
    });
    let router = router(AdminRouterState {
        control_plane: Arc::new(ControlPlane::new(Arc::clone(&runtime))),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    });
    (runtime, router)
}

fn computer() -> ComputerId {
    ComputerId::new_from_uuid(Uuid::from_u128(1))
}

/// One example of each runtime command. A new command fails to compile
/// here until it has one.
fn runtime_example(kind: RuntimeCommandKind) -> RuntimeCommand {
    match kind {
        RuntimeCommandKind::Desired => RuntimeCommand::Desired,
        RuntimeCommandKind::SetDesired => RuntimeCommand::SetDesired {
            choice: RuntimeChoice::Version {
                version: Version::new(3, 0, 148),
            },
            expected: Some(Version::new(3, 0, 147)),
        },
        RuntimeCommandKind::Update => RuntimeCommand::Update {
            computer: computer(),
            bundle: serde_json::from_value(serde_json::json!({
                "version": "a".repeat(40),
                "digest": "b".repeat(64),
                "url": "https://bucket.example.com/bundle",
            }))
            .unwrap(),
            confirm: computer(),
        },
        RuntimeCommandKind::Status => RuntimeCommand::Status {
            id: Uuid::from_u128(7),
        },
    }
}

/// One example of each command of every area.
fn examples() -> Vec<AdminCommand> {
    AdminCommandKind::iter()
        .flat_map(|area| match area {
            AdminCommandKind::Runtime => RuntimeCommandKind::iter()
                .map(runtime_example)
                .map(AdminCommand::Runtime)
                .collect::<Vec<_>>(),
        })
        .collect()
}

fn post(body: String, key: &str) -> Request<Body> {
    Request::post(ADMIN_PATH)
        .header(macro_authorization::INTERNAL_API_KEY_HEADER, key)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap()
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, serde_json::Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn every_command_round_trips_and_reaches_its_area() {
    let (runtime, router) = recording(Ok(RuntimeOutcome::Desired { desired: None }));

    for command in examples() {
        let json = serde_json::to_string(&command).unwrap();
        assert_eq!(
            serde_json::from_str::<AdminCommand>(&json).unwrap(),
            command,
            "{json}"
        );

        let (status, body) = send(&router, post(json, INTERNAL_KEY)).await;

        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(
            serde_json::from_value::<AdminOutcome>(body).unwrap(),
            AdminOutcome::Runtime(RuntimeOutcome::Desired { desired: None })
        );
        let AdminCommand::Runtime(sent) = command;
        assert_eq!(runtime.received.lock().unwrap().pop(), Some(sent));
    }
}

#[tokio::test]
async fn a_command_is_flat_json_tagged_by_area_and_command() {
    let (runtime, router) = recording(Ok(RuntimeOutcome::Desired { desired: None }));

    let (status, body) = send(
        &router,
        post(
            serde_json::json!({
                "area": "runtime",
                "command": "setDesired",
                "choice": { "kind": "newest" },
                "expected": "3.0.147",
            })
            .to_string(),
            INTERNAL_KEY,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        serde_json::json!({ "area": "runtime", "outcome": "desired", "desired": null })
    );
    assert_eq!(
        runtime.received.lock().unwrap().pop(),
        Some(RuntimeCommand::SetDesired {
            choice: RuntimeChoice::Newest,
            expected: Some(Version::new(3, 0, 147)),
        })
    );
}

#[tokio::test]
async fn an_unknown_field_or_command_is_refused_before_any_area() {
    let (runtime, router) = recording(Ok(RuntimeOutcome::Desired { desired: None }));

    for body in [
        serde_json::json!({ "area": "runtime", "command": "desired", "confim": "x" }),
        serde_json::json!({ "area": "runtime", "command": "promote" }),
        serde_json::json!({ "area": "channels", "command": "list" }),
    ] {
        let (status, answer) = send(&router, post(body.to_string(), INTERNAL_KEY)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(answer["error"], "invalid");
    }
    assert!(runtime.received.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_an_internal_caller_is_served() {
    let (runtime, router) = recording(Ok(RuntimeOutcome::Desired { desired: None }));

    let (status, _) = send(
        &router,
        post(
            serde_json::json!({ "area": "runtime", "command": "desired" }).to_string(),
            "wrong-key",
        ),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(runtime.received.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_area_error_keeps_its_kind_and_status() {
    let (_, router) = recording(Err(AdminError::Conflict {
        message: "the desired runtime changed since it was read: it is now 3.0.148".to_owned(),
    }));

    let (status, body) = send(
        &router,
        post(
            serde_json::json!({ "area": "runtime", "command": "desired" }).to_string(),
            INTERNAL_KEY,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        serde_json::from_value::<AdminError>(body).unwrap(),
        AdminError::Conflict {
            message: "the desired runtime changed since it was read: it is now 3.0.148"
                .to_owned(),
        }
    );
}

#[test]
fn the_openapi_description_names_the_command_outcome_and_error() {
    use utoipa::OpenApi;

    let description = AdminApi::openapi().to_json().unwrap();
    for name in ["AdminCommand", "AdminOutcome", "AdminError", "/internal/admin"] {
        assert!(description.contains(name), "{name}");
    }
}
