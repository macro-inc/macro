//! HTTP endpoints for asking to join a channel and answering those requests.

use super::ChannelsRouterState;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use channels_core::access_requests::{
    ChannelAccessRequest, ChannelAccessRequestErr, ChannelAccessRequestService,
    ChannelAccessRequestState, ResolveChannelAccessRequest,
};
use entity_access_core::{models::MemberParticipantRole, ports::EntityAccessService};
use entity_access_inbound::axum_extractors::ChannelAccessLevelExtractor;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use uuid::Uuid;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOnly,
};

/// Build the router for requests to join channels, nested beneath `/channels`.
pub fn channel_access_requests_router<S, Svc, Auth, T>(
    state: ChannelsRouterState<S, Svc, Auth>,
) -> Router<T>
where
    S: ChannelAccessRequestService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync,
{
    Router::new()
        .route(
            "/{channel_id}/access-requests/mine",
            get(my_access_request_handler::<S, Svc, Auth>)
                .put(request_access_handler::<S, Svc, Auth>)
                .delete(cancel_access_request_handler::<S, Svc, Auth>),
        )
        .route(
            "/{channel_id}/access-requests/{request_id}",
            get(get_access_request_handler::<S, Svc, Auth>),
        )
        .route(
            "/{channel_id}/access-requests/{request_id}/resolve",
            post(resolve_access_request_handler::<S, Svc, Auth>),
        )
        .with_state(state)
}

/// Path of the channel a requester asks to join.
#[derive(Debug, Deserialize)]
pub struct ChannelPath {
    /// Channel id.
    channel_id: Uuid,
}

/// Path of one request in a channel.
#[derive(Debug, Deserialize)]
pub struct AccessRequestPath {
    /// Request id; the channel comes from the access receipt.
    request_id: Uuid,
}

/// The HTTP form of a [`ChannelAccessRequestErr`]; the orphan rule keeps the
/// `IntoResponse` impl off the domain error.
#[derive(Debug)]
pub struct AccessRequestError(ChannelAccessRequestErr);

impl From<ChannelAccessRequestErr> for AccessRequestError {
    fn from(error: ChannelAccessRequestErr) -> Self {
        Self(error)
    }
}

impl std::fmt::Display for AccessRequestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl IntoResponse for AccessRequestError {
    fn into_response(self) -> axum::response::Response {
        let status = match &self.0 {
            ChannelAccessRequestErr::ChannelNotFound | ChannelAccessRequestErr::NotFound => {
                StatusCode::NOT_FOUND
            }
            ChannelAccessRequestErr::NotRequestable(_) => StatusCode::BAD_REQUEST,
            ChannelAccessRequestErr::Forbidden => StatusCode::FORBIDDEN,
            ChannelAccessRequestErr::Conflict => StatusCode::CONFLICT,
            ChannelAccessRequestErr::Cooldown(_) => StatusCode::TOO_MANY_REQUESTS,
            ChannelAccessRequestErr::Repo(error) => {
                tracing::error!(error=?error, "channel access request failed");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        let message = match &self.0 {
            ChannelAccessRequestErr::Repo(_) => "internal server error".to_string(),
            other => other.to_string(),
        };
        (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}

#[cfg(test)]
mod test;

/// Handler for `GET /channels/{channel_id}/access-requests/mine`.
#[utoipa::path(
    get,
    tag = "channels",
    operation_id = "get_my_channel_access_request",
    path = "/channels/{channel_id}/access-requests/mine",
    params(("channel_id" = Uuid, Path, description = "Channel ID")),
    responses(
        (status = 200, body = ChannelAccessRequestState),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn my_access_request_handler<
    S: ChannelAccessRequestService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<ChannelsRouterState<S, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(path): Path<ChannelPath>,
) -> Result<Json<ChannelAccessRequestState>, AccessRequestError> {
    Ok(Json(
        state
            .service
            .my_access_request(user.authorization.macro_user_id, path.channel_id)
            .await?,
    ))
}

/// Handler for `PUT /channels/{channel_id}/access-requests/mine`.
#[utoipa::path(
    put,
    tag = "channels",
    operation_id = "request_channel_access",
    path = "/channels/{channel_id}/access-requests/mine",
    params(("channel_id" = Uuid, Path, description = "Channel ID")),
    responses(
        (status = 200, body = ChannelAccessRequest),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 429, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn request_access_handler<
    S: ChannelAccessRequestService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<ChannelsRouterState<S, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(path): Path<ChannelPath>,
) -> Result<Json<ChannelAccessRequest>, AccessRequestError> {
    Ok(Json(
        state
            .service
            .request_access(user.authorization.macro_user_id, path.channel_id)
            .await?,
    ))
}

/// Handler for `DELETE /channels/{channel_id}/access-requests/mine`.
#[utoipa::path(
    delete,
    tag = "channels",
    operation_id = "cancel_channel_access_request",
    path = "/channels/{channel_id}/access-requests/mine",
    params(("channel_id" = Uuid, Path, description = "Channel ID")),
    responses(
        (status = 200),
        (status = 401, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn cancel_access_request_handler<
    S: ChannelAccessRequestService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<ChannelsRouterState<S, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(path): Path<ChannelPath>,
) -> Result<StatusCode, AccessRequestError> {
    state
        .service
        .cancel_access_request(user.authorization.macro_user_id, path.channel_id)
        .await?;
    Ok(StatusCode::OK)
}

/// Handler for `GET /channels/{channel_id}/access-requests/{request_id}`.
#[utoipa::path(
    get,
    tag = "channels",
    operation_id = "get_channel_access_request",
    path = "/channels/{channel_id}/access-requests/{request_id}",
    params(
        ("channel_id" = Uuid, Path, description = "Channel ID"),
        ("request_id" = Uuid, Path, description = "Access request ID"),
    ),
    responses(
        (status = 200, body = ChannelAccessRequest),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_access_request_handler<
    S: ChannelAccessRequestService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<ChannelsRouterState<S, Svc, Auth>>,
    access: ChannelAccessLevelExtractor<MemberParticipantRole, Svc, Auth>,
    Path(path): Path<AccessRequestPath>,
) -> Result<Json<ChannelAccessRequest>, AccessRequestError> {
    Ok(Json(
        state
            .service
            .get_access_request(access.entity_access_receipt, path.request_id)
            .await?,
    ))
}

/// Handler for `POST /channels/{channel_id}/access-requests/{request_id}/resolve`.
#[utoipa::path(
    post,
    tag = "channels",
    operation_id = "resolve_channel_access_request",
    path = "/channels/{channel_id}/access-requests/{request_id}/resolve",
    params(
        ("channel_id" = Uuid, Path, description = "Channel ID"),
        ("request_id" = Uuid, Path, description = "Access request ID"),
    ),
    request_body = ResolveChannelAccessRequest,
    responses(
        (status = 200, body = ChannelAccessRequest),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn resolve_access_request_handler<
    S: ChannelAccessRequestService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<ChannelsRouterState<S, Svc, Auth>>,
    access: ChannelAccessLevelExtractor<MemberParticipantRole, Svc, Auth>,
    Path(path): Path<AccessRequestPath>,
    Json(body): Json<ResolveChannelAccessRequest>,
) -> Result<Json<ChannelAccessRequest>, AccessRequestError> {
    Ok(Json(
        state
            .service
            .resolve_access_request(access.entity_access_receipt, path.request_id, body.decision)
            .await?,
    ))
}
