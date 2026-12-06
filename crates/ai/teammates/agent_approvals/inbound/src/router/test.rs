use super::*;
use agent_approvals_core::service::fakes::{AGENT, CHANNEL, OWNER, TEAMMATE, service};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use macro_authorization_core::models::InternalIdentityClaims;
use macro_authorization_core::models::MacroAuthorizationError;
use macro_authorization_core::models::ValidatedCredential;
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt;

/// Tokens name the caller and its credential: `key:<user>` is a user API
/// key, `session:<user>` a session, `api:<user>` a Macro API JWT.
#[derive(Clone)]
struct Authorization;

impl MacroAuthorizationService for Authorization {
    async fn authorize(&self, token: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        let (_, user) = token
            .split_once(':')
            .ok_or_else(|| Report::new(MacroAuthorizationError::InvalidCredentials))?;
        Ok(UserContext {
            user_id: user.into(),
            fusion_user_id: "fixture".into(),
            permissions: None,
            organization_id: None,
        })
    }

    async fn authorize_identity(
        &self,
        token: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        let mut credential = ValidatedCredential::session(self.authorize(token).await?);
        credential.origin = match token.split_once(':').map(|(kind, _)| kind) {
            Some("session") => CredentialOrigin::Session,
            Some("key") => CredentialOrigin::UserApiKey,
            Some("api") => CredentialOrigin::MacroApiJwt,
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(credential)
    }

    async fn authorize_user_api_key(
        &self,
        token: &str,
    ) -> Result<
        macro_authorization_core::models::AuthorizedUserApiKey,
        Report<MacroAuthorizationError>,
    > {
        Ok(macro_authorization_core::models::AuthorizedUserApiKey {
            user_context: self.authorize(token).await?,
            account_manager: None,
        })
    }

    async fn authorize_internal(
        &self,
        token: &str,
        _: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Ok(Some(self.authorize(token).await?))
    }
}

fn app() -> Router {
    let (service, _) = service();
    let state = ApprovalRouterState {
        service: Arc::new(service),
        authorization: MacroAuthorizationState::new(Arc::new(Authorization)),
    };
    Router::new()
        .nest("/agent-approvals/agent", agent_router(state.clone()))
        .nest("/agent-requests/approvals", card_router(state))
}

async fn send(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value, Option<String>) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {token}"));
    let request = match body {
        Some(body) => request
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let cache = response
        .headers()
        .get(CACHE_CONTROL)
        .map(|value| value.to_str().unwrap().to_owned());
    let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap(), cache)
}

#[tokio::test]
async fn an_approval_round_trip_over_http() {
    let app = app();
    let agent = format!("key:{AGENT}");
    let owner = format!("session:{OWNER}");
    let ask = serde_json::json!({
        "channelId": CHANNEL,
        "danger": "payment",
        "purpose": "Pay the $40 invoice?",
        "screenshot": {"fileId": "file-1", "width": 1280, "height": 800},
        "addressedTo": [],
    });

    let (status, created, cache) = send(
        &app,
        "POST",
        "/agent-approvals/agent/requests",
        &agent,
        Some(ask.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(cache.as_deref(), Some("private, no-store"));
    let request = created["requestId"].as_str().unwrap().to_owned();
    assert_eq!(
        created,
        serde_json::json!({
            "requestId": request,
            "status": "open",
            "danger": "payment",
            "expiresAt": "2026-12-04T13:00:00Z",
            "answeredAt": null,
            "usedAt": null,
        })
    );
    let (status, existing, _) = send(
        &app,
        "POST",
        "/agent-approvals/agent/requests",
        &agent,
        Some(ask),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(existing, created);

    let (status, card, _) = send(
        &app,
        "GET",
        &format!("/agent-requests/approvals/{request}"),
        &owner,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        card,
        serde_json::json!({
            "status": "open",
            "answeredBy": null,
            "answeredAt": null,
            "expiresAt": "2026-12-04T13:00:00Z",
            "canAnswer": true,
        })
    );

    let (status, refused, _) = send(
        &app,
        "POST",
        &format!("/agent-requests/approvals/{request}/approve"),
        &format!("session:{TEAMMATE}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused, serde_json::json!({"code": "forbidden"}));

    let (status, approved, _) = send(
        &app,
        "POST",
        &format!("/agent-requests/approvals/{request}/approve"),
        &owner,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(approved["status"], "approved");
    assert_eq!(approved["answeredBy"], OWNER);
    assert_eq!(approved["canAnswer"], false);

    let (status, refused, _) = send(
        &app,
        "POST",
        &format!("/agent-requests/approvals/{request}/decline"),
        &owner,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused, serde_json::json!({"code": "not_open"}));

    let use_path = format!("/agent-approvals/agent/requests/{request}/use");
    let (status, refused, _) = send(
        &app,
        "POST",
        &use_path,
        &agent,
        Some(serde_json::json!({"danger": "send_money"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused, serde_json::json!({"code": "danger_mismatch"}));

    let (status, used, _) = send(
        &app,
        "POST",
        &use_path,
        &agent,
        Some(serde_json::json!({"danger": "payment"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(used["status"], "approved");
    assert_eq!(used["usedAt"], "2026-12-04T12:00:00Z");

    let (status, refused, _) = send(
        &app,
        "POST",
        &use_path,
        &agent,
        Some(serde_json::json!({"danger": "payment"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused, serde_json::json!({"code": "already_used"}));

    let (status, read, _) = send(
        &app,
        "GET",
        &format!("/agent-approvals/agent/requests/{request}"),
        &agent,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read, used);
}

#[tokio::test]
async fn each_route_takes_only_its_own_credential() {
    let app = app();
    let request = Uuid::from_u128(1);
    for (method, path, token) in [
        (
            "POST",
            "/agent-approvals/agent/requests".to_owned(),
            format!("session:{AGENT}"),
        ),
        (
            "POST",
            "/agent-approvals/agent/requests".to_owned(),
            format!("api:{AGENT}"),
        ),
        (
            "GET",
            format!("/agent-approvals/agent/requests/{request}"),
            format!("session:{AGENT}"),
        ),
        (
            "GET",
            format!("/agent-requests/approvals/{request}"),
            format!("key:{OWNER}"),
        ),
        (
            "POST",
            format!("/agent-requests/approvals/{request}/approve"),
            format!("key:{AGENT}"),
        ),
        (
            "POST",
            format!("/agent-requests/approvals/{request}/decline"),
            format!("api:{OWNER}"),
        ),
    ] {
        let (status, body, _) = send(&app, method, &path, &token, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path} {token}");
        assert_eq!(body, serde_json::json!({"code": "unauthorized"}));
    }
}

#[tokio::test]
async fn a_malformed_body_is_refused_after_admission() {
    let app = app();
    // A person's own key is no agent, whatever the body.
    let (status, body, _) = send(
        &app,
        "POST",
        "/agent-approvals/agent/requests",
        &format!("key:{OWNER}"),
        Some(serde_json::json!({"nonsense": true})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::json!({"code": "invalid_agent"}));

    // Screenshot dimensions are required with the file.
    let (status, body, _) = send(
        &app,
        "POST",
        "/agent-approvals/agent/requests",
        &format!("key:{AGENT}"),
        Some(serde_json::json!({
            "channelId": CHANNEL,
            "danger": "payment",
            "purpose": "Pay?",
            "screenshot": {"fileId": "file-1"},
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, serde_json::json!({"code": "invalid_request"}));
}
