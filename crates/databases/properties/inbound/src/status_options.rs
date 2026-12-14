//! REST adapter for editing personal and team Status catalogs.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{patch, post, put},
};
use feature_flags_core::FeatureFlags;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    MacroAuthorizationExtractor, MacroAuthorizationState, UserOrInternal,
};
use properties_core::status_options::{
    CreateStatusOptionRequest, ReorderStatusOptionsRequest, StatusOptionsError,
    StatusOptionsRepository, StatusOptionsService, UpdateStatusOptionRequest,
};
use properties_types::service::property_option::PropertyOption;
use serde::Deserialize;
use uuid::Uuid;

/// Which catalog archiving a built-in status changes.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ArchiveStatusOptionQuery {
    /// For a built-in status, the team's catalog whose copy to archive;
    /// omitted for the caller's own. Ignored for a catalog's own status.
    #[serde(default)]
    pub team_id: Option<Uuid>,
}

/// The catalog use case and shared request authentication.
pub struct StatusOptionsRouterState<R, F, Auth> {
    pub service: Arc<StatusOptionsService<R, F>>,
    pub authorization: MacroAuthorizationState<Auth>,
}

impl<R, F, Auth> Clone for StatusOptionsRouterState<R, F, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<R, F, Auth> FromRef<StatusOptionsRouterState<R, F, Auth>> for MacroAuthorizationState<Auth>
where
    R: Send + Sync,
    F: Send + Sync,
{
    fn from_ref(state: &StatusOptionsRouterState<R, F, Auth>) -> Self {
        state.authorization.clone()
    }
}

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct StatusOptionsHttpError(#[from] StatusOptionsError);

impl IntoResponse for StatusOptionsHttpError {
    fn into_response(self) -> Response {
        let status = match self.0 {
            StatusOptionsError::NotFound => StatusCode::NOT_FOUND,
            StatusOptionsError::Forbidden | StatusOptionsError::FeatureDisabled => {
                StatusCode::FORBIDDEN
            }
            StatusOptionsError::Invalid(_) => StatusCode::BAD_REQUEST,
            StatusOptionsError::Conflict(_) => StatusCode::CONFLICT,
            StatusOptionsError::Storage(ref error) => {
                tracing::error!(?error, "status catalog storage failed");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, self.0.to_string()).into_response()
    }
}

/// The same callers as the generic option routes.
type Caller<Auth> = MacroAuthorizationExtractor<Auth, UserOrInternal>;

/// Add a status to the caller's catalog or their team's.
#[utoipa::path(
    post,
    path = "/properties/status_options",
    operation_id = "create_status_option",
    request_body = CreateStatusOptionRequest,
    responses(
        (status = 201, body = PropertyOption),
        (status = 400, description = "Invalid name, group or color"),
        (status = 403, description = "Custom task statuses are not enabled for the caller, or not an owner or admin of the team"),
        (status = 409, description = "Duplicate name, id in use, or the catalog is full"),
    ),
    tags = ["Properties"]
)]
#[tracing::instrument(skip_all, err)]
pub async fn create_status_option<R, F, Auth>(
    State(state): State<StatusOptionsRouterState<R, F, Auth>>,
    user: Caller<Auth>,
    Json(body): Json<CreateStatusOptionRequest>,
) -> Result<(StatusCode, Json<PropertyOption>), StatusOptionsHttpError>
where
    R: StatusOptionsRepository,
    F: FeatureFlags,
    Auth: MacroAuthorizationService,
{
    let user = user.authorization.user.macro_user_id;
    let option = state.service.create(&user, &body).await?;
    Ok((StatusCode::CREATED, Json(option)))
}

/// Rename or recolor a status.
///
/// Editing a built-in status edits the catalog's copy of it, copying every
/// built-in into the catalog on its first such edit.
#[utoipa::path(
    patch,
    path = "/properties/status_options/{option_id}",
    operation_id = "update_status_option",
    params(("option_id" = Uuid, Path, description = "Status option ID")),
    request_body = UpdateStatusOptionRequest,
    responses(
        (status = 200, body = PropertyOption),
        (status = 400, description = "Invalid name or color"),
        (status = 403, description = "Custom task statuses are not enabled for the caller, or not an owner or admin of the team"),
        (status = 404, description = "No active status the caller can edit"),
        (status = 409, description = "Duplicate name"),
    ),
    tags = ["Properties"]
)]
#[tracing::instrument(skip_all, fields(option_id = %option_id), err)]
pub async fn update_status_option<R, F, Auth>(
    State(state): State<StatusOptionsRouterState<R, F, Auth>>,
    user: Caller<Auth>,
    Path(option_id): Path<Uuid>,
    Json(body): Json<UpdateStatusOptionRequest>,
) -> Result<Json<PropertyOption>, StatusOptionsHttpError>
where
    R: StatusOptionsRepository,
    F: FeatureFlags,
    Auth: MacroAuthorizationService,
{
    let user = user.authorization.user.macro_user_id;
    Ok(Json(state.service.update(&user, option_id, &body).await?))
}

/// Set the order of a catalog's statuses.
#[utoipa::path(
    put,
    path = "/properties/status_options/order",
    operation_id = "reorder_status_options",
    request_body = ReorderStatusOptionsRequest,
    responses(
        (status = 204, description = "Reordered"),
        (status = 403, description = "Custom task statuses are not enabled for the caller, or not an owner or admin of the team"),
        (status = 404, description = "The ids are not every active status of the catalog, each once"),
    ),
    tags = ["Properties"]
)]
#[tracing::instrument(skip_all, err)]
pub async fn reorder_status_options<R, F, Auth>(
    State(state): State<StatusOptionsRouterState<R, F, Auth>>,
    user: Caller<Auth>,
    Json(body): Json<ReorderStatusOptionsRequest>,
) -> Result<StatusCode, StatusOptionsHttpError>
where
    R: StatusOptionsRepository,
    F: FeatureFlags,
    Auth: MacroAuthorizationService,
{
    let user = user.authorization.user.macro_user_id;
    state.service.reorder(&user, &body).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Archive a status: tasks keep it, pickers stop offering it.
///
/// Archiving a built-in status archives the catalog's copy of it, as an
/// edit does.
#[utoipa::path(
    post,
    path = "/properties/status_options/{option_id}/archive",
    operation_id = "archive_status_option",
    params(
        ("option_id" = Uuid, Path, description = "Status option ID"),
        ArchiveStatusOptionQuery,
    ),
    responses(
        (status = 200, body = PropertyOption),
        (status = 403, description = "Custom task statuses are not enabled for the caller, or not an owner or admin of the team"),
        (status = 404, description = "No status the caller can edit"),
        (status = 409, description = "The catalog's last unstarted or completed status"),
    ),
    tags = ["Properties"]
)]
#[tracing::instrument(skip_all, fields(option_id = %option_id), err)]
pub async fn archive_status_option<R, F, Auth>(
    State(state): State<StatusOptionsRouterState<R, F, Auth>>,
    user: Caller<Auth>,
    Path(option_id): Path<Uuid>,
    Query(query): Query<ArchiveStatusOptionQuery>,
) -> Result<Json<PropertyOption>, StatusOptionsHttpError>
where
    R: StatusOptionsRepository,
    F: FeatureFlags,
    Auth: MacroAuthorizationService,
{
    let user = user.authorization.user.macro_user_id;
    Ok(Json(
        state
            .service
            .archive(&user, option_id, query.team_id)
            .await?,
    ))
}

/// Mount the status catalog routes.
pub fn router<R, F, Auth, S>(state: StatusOptionsRouterState<R, F, Auth>) -> Router<S>
where
    R: StatusOptionsRepository,
    F: FeatureFlags + 'static,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    Router::new()
        .route("/status_options", post(create_status_option::<R, F, Auth>))
        .route(
            "/status_options/order",
            put(reorder_status_options::<R, F, Auth>),
        )
        .route(
            "/status_options/{option_id}",
            patch(update_status_option::<R, F, Auth>),
        )
        .route(
            "/status_options/{option_id}/archive",
            post(archive_status_option::<R, F, Auth>),
        )
        .with_state(state)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn custom_statuses_off_is_forbidden_and_a_missing_status_not_found() {
        let response = StatusOptionsHttpError(StatusOptionsError::FeatureDisabled).into_response();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let response = StatusOptionsHttpError(StatusOptionsError::NotFound).into_response();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
