use super::*;
use crate::domain::models::{Piece, Provisioned};
use async_trait::async_trait;
use axum::{body::Body, http::Request};
use macro_authorization::{
    InternalAuthConfig, MacroAuthorizationServiceImpl, NoBotAuthorizer, NoUserApiKeyAuthorizer,
    NoopMacroAuthJwtValidator,
};
use std::sync::Mutex;
use tower::ServiceExt;

const KEY: &str = "synthetic-provisioner-key";
const TEAM: &str = "00000000-0000-7000-8000-000000000272";

/// Answers every call with the scripted results and records the budgets.
struct Scripted {
    provision: Result<Provisioned, ProvisionError>,
    inspect: Result<Readiness, ProvisionError>,
    budgets: Mutex<Vec<Duration>>,
}

#[async_trait]
impl TeamVaults for Scripted {
    async fn provision(&self, _: TeamId, budget: Duration) -> Result<Provisioned, ProvisionError> {
        self.budgets.lock().expect("budgets").push(budget);
        self.provision.clone()
    }

    async fn inspect(&self, _: TeamId) -> Result<Readiness, ProvisionError> {
        self.inspect
    }
}

fn router(vaults: Arc<Scripted>) -> Router {
    let authorization = MacroAuthorizationServiceImpl::new(
        NoopMacroAuthJwtValidator,
        InternalAuthConfig {
            api_key: KEY.into(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    vault_router(VaultRouterState::new(
        vaults,
        MacroAuthorizationState::new(Arc::new(authorization)),
    ))
}

fn scripted(
    provision: Result<Provisioned, ProvisionError>,
    inspect: Result<Readiness, ProvisionError>,
) -> Arc<Scripted> {
    Arc::new(Scripted {
        provision,
        inspect,
        budgets: Mutex::default(),
    })
}

fn put(team: &str, key: Option<&str>, body: &str) -> Request<Body> {
    let mut request = Request::put(format!("/internal/teams/{team}/vault"))
        .header("content-type", "application/json");
    if let Some(key) = key {
        request = request.header("x-internal-auth-key", key);
    }
    request.body(Body::from(body.to_owned())).expect("request")
}

fn get(team: &str) -> Request<Body> {
    Request::get(format!("/internal/teams/{team}/vault"))
        .header("x-internal-auth-key", KEY)
        .body(Body::empty())
        .expect("request")
}

async fn answer(router: Router, request: Request<Body>) -> (StatusCode, serde_json::Value) {
    let response = router.oneshot(request).await.expect("response");
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("body");
    (
        status,
        serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn provisioning_needs_the_internal_key() {
    let vaults = scripted(Ok(Provisioned::default()), Ok(Readiness::Ready));
    let body = r#"{"deadline_ms":7500}"#;

    let (missing, _) = answer(router(vaults.clone()), put(TEAM, None, body)).await;
    let (wrong, _) = answer(router(vaults.clone()), put(TEAM, Some("other"), body)).await;
    let bearer = Request::put(format!("/internal/teams/{TEAM}/vault"))
        .header("content-type", "application/json")
        .header("authorization", "Bearer synthetic-user-jwt")
        .body(Body::from(body))
        .expect("request");
    let (user, _) = answer(router(vaults.clone()), bearer).await;

    assert_eq!(missing, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong, StatusCode::UNAUTHORIZED);
    assert_eq!(user, StatusCode::UNAUTHORIZED);
    assert!(vaults.budgets.lock().expect("budgets").is_empty());
}

#[tokio::test]
async fn a_bad_team_id_or_budget_is_a_bad_request() {
    let vaults = scripted(Ok(Provisioned::default()), Ok(Readiness::Ready));
    for (team, body) in [
        ("not-a-uuid", r#"{"deadline_ms":7500}"#),
        (TEAM, r#"{"deadline_ms":0}"#),
        (TEAM, r#"{"deadline_ms":30001}"#),
        (TEAM, r#"{"deadline_unix_ms":7500}"#),
    ] {
        let (status, _) = answer(router(vaults.clone()), put(team, Some(KEY), body)).await;
        assert!(status.is_client_error(), "{team} {body}: {status}");
    }
    assert!(vaults.budgets.lock().expect("budgets").is_empty());
}

#[tokio::test]
async fn provisioning_reports_ready_with_whether_it_wrote() {
    let vaults = scripted(
        Ok(Provisioned {
            created: vec![Piece::Namespace],
        }),
        Ok(Readiness::Ready),
    );

    let (status, body) = answer(
        router(vaults.clone()),
        put(TEAM, Some(KEY), r#"{"deadline_ms":7500}"#),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, serde_json::json!({"state":"ready","created":true}));
    assert_eq!(
        *vaults.budgets.lock().expect("budgets"),
        [Duration::from_millis(7500)]
    );
}

#[tokio::test]
async fn provisioning_failures_map_to_conflict_and_unavailable() {
    for (error, status, body) in [
        (
            ProvisionError::Incompatible(Piece::JwtConfig),
            StatusCode::CONFLICT,
            serde_json::json!({"state":"incompatible","piece":"jwt_config"}),
        ),
        (
            ProvisionError::DeadlinePassed,
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({"state":"unavailable","reason":"deadline"}),
        ),
        (
            ProvisionError::NamespaceBusy,
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({"state":"unavailable","reason":"busy"}),
        ),
        (
            ProvisionError::Unavailable(UnavailableCause::Signer),
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({"state":"unavailable","reason":"signer"}),
        ),
        (
            ProvisionError::Unavailable(UnavailableCause::Forbidden),
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({"state":"unavailable","reason":"openbao"}),
        ),
    ] {
        let vaults = scripted(Err(error), Ok(Readiness::Ready));
        let answered = answer(
            router(vaults),
            put(TEAM, Some(KEY), r#"{"deadline_ms":7500}"#),
        )
        .await;
        assert_eq!(answered, (status, body), "{error:?}");
    }
}

#[tokio::test]
async fn inspection_reports_every_state_and_only_unavailable_fails() {
    for (readiness, status, body) in [
        (
            Ok(Readiness::Absent),
            StatusCode::OK,
            serde_json::json!({"state":"absent"}),
        ),
        (
            Ok(Readiness::Partial),
            StatusCode::OK,
            serde_json::json!({"state":"partial"}),
        ),
        (
            Ok(Readiness::Ready),
            StatusCode::OK,
            serde_json::json!({"state":"ready"}),
        ),
        (
            Ok(Readiness::Incompatible(Piece::ServiceRole)),
            StatusCode::OK,
            serde_json::json!({"state":"incompatible","piece":"service_role"}),
        ),
        (
            Err(ProvisionError::NamespaceBusy),
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({"state":"unavailable","reason":"busy"}),
        ),
    ] {
        let label = format!("{readiness:?}");
        let vaults = scripted(Ok(Provisioned::default()), readiness);
        assert_eq!(
            answer(router(vaults), get(TEAM)).await,
            (status, body),
            "{label}"
        );
    }
}
