//! Authenticated REST adapter for task completion settings.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    AccountHolderOrInternal, MacroAuthorizationExtractor, MacroAuthorizationState,
};
use serde::Deserialize;
use uuid::Uuid;

use properties_core::task_settings::{
    TaskSettings, TaskSettingsError, TaskSettingsRepository, TaskSettingsScope, TaskSettingsService,
};

/// Independent settings use case and shared request authentication.
pub struct TaskSettingsRouterState<R, Auth> {
    /// Domain service that resolves scope and authorizes policy changes.
    pub service: Arc<TaskSettingsService<R>>,
    /// Authentication used by both request extraction and credential gates.
    pub authorization: MacroAuthorizationState<Auth>,
}

impl<R, Auth> Clone for TaskSettingsRouterState<R, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<R, Auth> FromRef<TaskSettingsRouterState<R, Auth>> for MacroAuthorizationState<Auth>
where
    R: Send + Sync,
{
    fn from_ref(state: &TaskSettingsRouterState<R, Auth>) -> Self {
        state.authorization.clone()
    }
}

/// Setting write scoped to the controller the user last viewed.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct PatchTaskSettingsRequest {
    pub scope: TaskSettingsScope,
    pub team_id: Option<Uuid>,
    pub prevent_completing_blocked_tasks: bool,
}

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct TaskSettingsHttpError(#[from] TaskSettingsError);

impl IntoResponse for TaskSettingsHttpError {
    fn into_response(self) -> Response {
        let status = match self.0 {
            TaskSettingsError::NotFound => StatusCode::NOT_FOUND,
            TaskSettingsError::Forbidden => StatusCode::FORBIDDEN,
            TaskSettingsError::Conflict => StatusCode::CONFLICT,
            TaskSettingsError::Storage(ref error) => {
                tracing::error!(?error, "task settings storage failed");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, status.canonical_reason().unwrap_or("error")).into_response()
    }
}

/// Read the authenticated user's personal and current-team completion policies.
#[utoipa::path(
    get,
    path = "/properties/task_settings",
    operation_id = "get_task_settings",
    responses((status = 200, body = TaskSettings), (status = 401), (status = 404), (status = 500))
)]
#[tracing::instrument(skip_all, err)]
pub async fn get_task_settings<R: TaskSettingsRepository, Auth: MacroAuthorizationService>(
    State(state): State<TaskSettingsRouterState<R, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
) -> Result<Json<TaskSettings>, TaskSettingsHttpError> {
    let user_id = user.authorization.user.user_context.user_id.clone();
    state
        .service
        .read(
            &user_id,
            macro_authorization_inbound::is_program_run(
                user.authorization.user.attribution(),
                &headers,
            ),
        )
        .await
        .map(Json)
        .map_err(TaskSettingsHttpError)
}

/// Update the selected policy after domain authorization and scope checks.
#[utoipa::path(
    patch,
    path = "/properties/task_settings",
    operation_id = "patch_task_settings",
    request_body = PatchTaskSettingsRequest,
    responses((status = 200, body = TaskSettings), (status = 401), (status = 403), (status = 409), (status = 500))
)]
#[tracing::instrument(skip_all, err)]
pub async fn patch_task_settings<R: TaskSettingsRepository, Auth: MacroAuthorizationService>(
    State(state): State<TaskSettingsRouterState<R, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Json(body): Json<PatchTaskSettingsRequest>,
) -> Result<Json<TaskSettings>, TaskSettingsHttpError> {
    let user_id = user.authorization.user.user_context.user_id.clone();
    state
        .service
        .patch(
            &user_id,
            macro_authorization_inbound::is_program_run(
                user.authorization.user.attribution(),
                &headers,
            ),
            body.scope,
            body.team_id,
            body.prevent_completing_blocked_tasks,
        )
        .await
        .map(Json)
        .map_err(TaskSettingsHttpError)
}

/// Mount account-holder settings routes; the domain service also refuses program writes.
pub fn router<R, Auth, S>(state: TaskSettingsRouterState<R, Auth>) -> Router<S>
where
    R: TaskSettingsRepository,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    Router::new()
        .route("/task_settings", get(get_task_settings::<R, Auth>))
        .route(
            "/task_settings",
            axum::routing::patch(patch_task_settings::<R, Auth>),
        )
        .with_state(state)
}
