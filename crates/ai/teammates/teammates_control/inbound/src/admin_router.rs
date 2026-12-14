//! `POST /internal/admin`: an [`AdminCommand`] in, an [`AdminOutcome`] out,
//! or an [`AdminError`] with its status. Only a caller with the operator
//! key (not the internal API key other services share) is served;
//! `teammates_admin` and the rollout workflows call it.

use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use zeroize::Zeroizing;

use teammates_control_core::wire::{GITHUB_RUN_HEADER, OPERATOR_KEY_HEADER};
use teammates_control_core::{Actor, AdminCommand, AdminCommands, AdminError, AdminOutcome};

#[cfg(test)]
mod test;

/// The route's path.
///
/// Not behind `require_internal`: operators and the deploy workflows call it
/// with the operator key, which no service holds, and the internal key is
/// refused here.
pub const ADMIN_PATH: &str = "/internal/admin"; // ast-grep-ignore: rust-internal-routes-require-internal

/// The control plane's OpenAPI description.
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(run),
    components(schemas(AdminCommand, AdminOutcome, AdminError))
)]
pub struct AdminApi;

/// The operator key callers must present: `TEAMMATES_OPERATOR_KEY`, held by
/// this service, the deploy workflows and operators, and no other service.
/// Its `Debug` hides it.
#[derive(Clone)]
pub struct OperatorKey(Arc<Zeroizing<String>>);

impl OperatorKey {
    /// The key; an empty one admits no one.
    pub fn new(key: String) -> Self {
        Self(Arc::new(Zeroizing::new(key)))
    }

    /// Whether `presented` is the key, compared in constant time.
    fn admits(&self, presented: &[u8]) -> bool {
        !self.0.is_empty() && constant_time_eq::constant_time_eq(self.0.as_bytes(), presented)
    }
}

impl std::fmt::Debug for OperatorKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OperatorKey(..)")
    }
}

/// Router state.
pub struct AdminRouterState<Plane> {
    /// The control plane ([`teammates_control_core::ControlPlane`]): the audit log
    /// and every area's handler.
    pub control_plane: Arc<Plane>,
    /// The key callers must present.
    pub operator_key: OperatorKey,
}

impl<Plane> Clone for AdminRouterState<Plane> {
    fn clone(&self) -> Self {
        Self {
            control_plane: Arc::clone(&self.control_plane),
            operator_key: self.operator_key.clone(),
        }
    }
}

/// `POST /internal/admin`.
pub fn router<Plane: AdminCommands>(state: AdminRouterState<Plane>) -> Router {
    Router::new()
        .route(ADMIN_PATH, post(run::<Plane>))
        .with_state(state)
}

/// Who sent the request, once it presented the operator key.
fn actor(key: &OperatorKey, headers: &HeaderMap) -> Result<Actor, AdminError> {
    let presented = headers
        .get(OPERATOR_KEY_HEADER)
        .map(|value| value.as_bytes())
        .ok_or(AdminError::Unauthorized)?;
    if !key.admits(presented) {
        return Err(AdminError::Unauthorized);
    }
    match headers.get(GITHUB_RUN_HEADER) {
        None => Ok(Actor::Operator),
        Some(run) => run
            .to_str()
            .ok()
            .and_then(|run| run.parse().ok())
            .map(|run_id| Actor::GithubRun { run_id })
            .ok_or_else(|| AdminError::Invalid {
                message: format!("{GITHUB_RUN_HEADER} is not a run id"),
            }),
    }
}

/// Run one operator command.
#[utoipa::path(
    post,
    path = "/internal/admin",
    request_body = AdminCommand,
    responses(
        (status = 200, body = AdminOutcome),
        (status = 400, body = AdminError),
        (status = 401, body = AdminError),
        (status = 404, body = AdminError),
        (status = 409, body = AdminError),
        (status = 422, body = AdminError),
        (status = 500, body = AdminError),
        (status = 502, body = AdminError),
        (status = 501, body = AdminError),
        (status = 503, body = AdminError),
    )
)]
async fn run<Plane: AdminCommands>(
    State(state): State<AdminRouterState<Plane>>,
    headers: HeaderMap,
    command: Result<Json<AdminCommand>, JsonRejection>,
) -> Result<Json<AdminOutcome>, AdminErrorResponse> {
    let actor = actor(&state.operator_key, &headers).map_err(AdminErrorResponse)?;
    let Json(command) = command.map_err(|rejection| {
        AdminErrorResponse(AdminError::Invalid {
            message: rejection.body_text(),
        })
    })?;
    Ok(Json(
        state
            .control_plane
            .run(actor, command)
            .await
            .map_err(AdminErrorResponse)?,
    ))
}

/// An [`AdminError`] as a response.
pub struct AdminErrorResponse(pub AdminError);

impl IntoResponse for AdminErrorResponse {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            AdminError::Unauthorized => StatusCode::UNAUTHORIZED,
            AdminError::Invalid { .. } => StatusCode::BAD_REQUEST,
            AdminError::NotFound { .. } => StatusCode::NOT_FOUND,
            AdminError::Conflict { .. } | AdminError::Busy { .. } => StatusCode::CONFLICT,
            AdminError::Refused { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            AdminError::Unavailable { .. } => StatusCode::SERVICE_UNAVAILABLE,
            AdminError::Upstream { .. } => StatusCode::BAD_GATEWAY,
            AdminError::NotYet { .. } => StatusCode::NOT_IMPLEMENTED,
            AdminError::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, Json(self.0)).into_response()
    }
}
