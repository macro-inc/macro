//! `POST /internal/admin`: an [`AdminCommand`] in, an [`AdminOutcome`] out,
//! or an [`AdminError`] with its status. Internal callers only (the
//! internal API key); `teammates_admin` and the rollout workflows call it.

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRef, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    InternalOnly, MacroAuthorizationExtractor, MacroAuthorizationState,
};

use teammates_control_core::{AdminCommand, AdminError, AdminOutcome, ControlPlane, RuntimeArea};

#[cfg(test)]
mod test;

/// The route's path.
pub const ADMIN_PATH: &str = "/internal/admin";

/// The control plane's OpenAPI description.
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(run),
    components(schemas(AdminCommand, AdminOutcome, AdminError))
)]
pub struct AdminApi;

/// Router state.
pub struct AdminRouterState<Runtime, Auth> {
    /// Every area's handler.
    pub control_plane: Arc<ControlPlane<Runtime>>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<Runtime, Auth> Clone for AdminRouterState<Runtime, Auth> {
    fn clone(&self) -> Self {
        Self {
            control_plane: Arc::clone(&self.control_plane),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Runtime, Auth> FromRef<AdminRouterState<Runtime, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &AdminRouterState<Runtime, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// `POST /internal/admin`.
pub fn router<Runtime: RuntimeArea, Auth: MacroAuthorizationService>(
    state: AdminRouterState<Runtime, Auth>,
) -> Router {
    Router::new()
        .route(ADMIN_PATH, post(run::<Runtime, Auth>))
        .with_state(state)
}

/// Run one operator command.
#[utoipa::path(
    post,
    path = "/internal/admin",
    request_body = AdminCommand,
    responses(
        (status = 200, body = AdminOutcome),
        (status = 400, body = AdminError),
        (status = 404, body = AdminError),
        (status = 409, body = AdminError),
        (status = 422, body = AdminError),
        (status = 500, body = AdminError),
        (status = 502, body = AdminError),
        (status = 501, body = AdminError),
        (status = 503, body = AdminError),
    )
)]
async fn run<Runtime: RuntimeArea, Auth: MacroAuthorizationService>(
    State(state): State<AdminRouterState<Runtime, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    command: Result<Json<AdminCommand>, JsonRejection>,
) -> Result<Json<AdminOutcome>, AdminErrorResponse> {
    let Json(command) = command.map_err(|rejection| {
        AdminErrorResponse(AdminError::Invalid {
            message: rejection.body_text(),
        })
    })?;
    Ok(Json(
        state
            .control_plane
            .run(command)
            .await
            .map_err(AdminErrorResponse)?,
    ))
}

/// An [`AdminError`] as a response.
pub struct AdminErrorResponse(pub AdminError);

impl IntoResponse for AdminErrorResponse {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            AdminError::Invalid { .. } => StatusCode::BAD_REQUEST,
            AdminError::NotFound { .. } => StatusCode::NOT_FOUND,
            AdminError::Conflict { .. } => StatusCode::CONFLICT,
            AdminError::Refused { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            AdminError::Unavailable { .. } => StatusCode::SERVICE_UNAVAILABLE,
            AdminError::Upstream { .. } => StatusCode::BAD_GATEWAY,
            AdminError::NotYet { .. } => StatusCode::NOT_IMPLEMENTED,
            AdminError::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, Json(self.0)).into_response()
    }
}
