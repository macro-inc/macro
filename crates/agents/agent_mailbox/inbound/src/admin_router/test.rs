//! `POST /internal/admin/mail` as the harness calls it: a command round-trips
//! through JSON to the mail admin, only an internal caller is served, and a
//! refusal is the control plane's error with its status.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use macro_authorization_core::models::{
    InternalIdentityClaims, MacroAuthorizationError, ValidatedCredential,
};
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt;

use teammates_control_core::areas::mail::MAIL_ADMIN_PATH;

use super::*;
use agent_mailbox_core::admin::test::{Admin, admin, agent};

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

fn router(admin: Arc<Admin>) -> Router {
    mail_admin_router(MailAdminRouterState {
        admin,
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    })
}

async fn send(
    router: &Router,
    command: &MailCommand,
    key: &str,
) -> (StatusCode, serde_json::Value) {
    let request = Request::post(MAIL_ADMIN_PATH)
        .header(macro_authorization_inbound::INTERNAL_API_KEY_HEADER, key)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_string(command).unwrap()))
        .unwrap();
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
async fn a_release_round_trips_and_answers_its_outcome() {
    let admin = Arc::new(admin());
    let router = router(Arc::clone(&admin));

    let (status, body) = send(
        &router,
        &MailCommand::Release {
            agent: agent("ada"),
            confirm: agent("ada"),
        },
        INTERNAL_KEY,
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        serde_json::json!({ "outcome": "released", "mailbox": "inbox-ada" })
    );
    assert_eq!(*admin_released(&admin), vec![agent("ada")]);
}

fn admin_released(
    admin: &Admin,
) -> std::sync::MutexGuard<'_, Vec<macro_user_id::user_id::MacroUserIdStr<'static>>> {
    admin.records().released.lock().unwrap()
}

#[tokio::test]
async fn only_an_internal_caller_is_served() {
    let admin = Arc::new(admin());
    let router = router(Arc::clone(&admin));

    let (status, _) = send(
        &router,
        &MailCommand::Release {
            agent: agent("ada"),
            confirm: agent("ada"),
        },
        "wrong-key",
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(admin_released(&admin).is_empty());
}

#[tokio::test]
async fn a_refusal_is_the_control_planes_error_with_its_status() {
    let router = router(Arc::new(admin()));

    let (seated, seated_body) = send(
        &router,
        &MailCommand::Release {
            agent: agent("ben"),
            confirm: agent("ben"),
        },
        INTERNAL_KEY,
    )
    .await;
    let (unconfirmed, unconfirmed_body) = send(
        &router,
        &MailCommand::DeleteOrphan {
            mailbox: "lost".to_owned(),
            confirm: "inbox-ada".to_owned(),
        },
        INTERNAL_KEY,
    )
    .await;
    let (missing, missing_body) = send(
        &router,
        &MailCommand::DeleteOrphan {
            mailbox: "gone".to_owned(),
            confirm: "gone".to_owned(),
        },
        INTERNAL_KEY,
    )
    .await;

    assert_eq!(seated, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(seated_body["error"], "refused");
    assert!(
        !seated_body.to_string().contains("ben@"),
        "a refusal never names the agent's email: {seated_body}"
    );
    assert_eq!(unconfirmed, StatusCode::BAD_REQUEST);
    assert_eq!(unconfirmed_body["error"], "invalid");
    assert_eq!(missing, StatusCode::NOT_FOUND);
    assert_eq!(missing_body["error"], "notFound");
}
