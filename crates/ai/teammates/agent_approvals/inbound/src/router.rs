//! Approval routes. Agent routes take only the agent's own user API key;
//! card routes take only a person's session. Handlers extract the caller and
//! raw input; bodies reach the service as `Result`s so admission runs first.
use agent_approvals_core::{
    models::{
        AgentApprovalState, Answer, ApprovalRequestBody, ApprovalRequestState, UseApprovalBody,
    },
    ports::ApprovalError,
    service::{AgentApprovalService, Requested},
};
use axum::{
    Json, Router,
    extract::{FromRef, Path, State, rejection::JsonRejection},
    http::{HeaderValue, StatusCode, header::CACHE_CONTROL},
    middleware::map_response,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use macro_authorization_core::models::CredentialOrigin;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::MacroAuthorizationExtractor;
use macro_authorization_inbound::MacroAuthorizationState;
use macro_authorization_inbound::UserOnly;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Composition-owned service and authenticated transport state.
pub struct ApprovalRouterState<A> {
    /// Approval use cases; owns every policy decision.
    pub service: Arc<AgentApprovalService>,
    /// Shared Macro credential-validation boundary.
    pub authorization: MacroAuthorizationState<A>,
}

impl<A> Clone for ApprovalRouterState<A> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<A> FromRef<ApprovalRouterState<A>> for MacroAuthorizationState<A> {
    fn from_ref(state: &ApprovalRouterState<A>) -> Self {
        state.authorization.clone()
    }
}

/// Agent routes, nested at `/agent-approvals/agent`.
pub fn agent_router<A: MacroAuthorizationService, T: Send + Sync + 'static>(
    state: ApprovalRouterState<A>,
) -> Router<T> {
    Router::new()
        .route("/requests", post(request::<A>))
        .route("/requests/{request}", get(agent_request::<A>))
        .route("/requests/{request}/use", post(use_approval::<A>))
        .layer(map_response(no_store))
        .with_state(state)
}

/// Card routes for people in the request's channel, nested at
/// `/agent-requests/approvals`.
pub fn card_router<A: MacroAuthorizationService, T: Send + Sync + 'static>(
    state: ApprovalRouterState<A>,
) -> Router<T> {
    Router::new()
        .route("/{request}", get(state_of::<A>))
        .route("/{request}/approve", post(approve::<A>))
        .route("/{request}/decline", post(decline::<A>))
        .layer(map_response(no_store))
        .with_state(state)
}

/// Approval state changes from moment to moment; never cache it.
async fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    response
}

/// Closed, payload-free failure codes of the approvals API.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = AgentApprovalFailureCode)]
pub enum FailureCode {
    /// The route needs another kind of credential: an agent's own user API
    /// key, or a person's session.
    Unauthorized,
    /// The caller is not an admitted agent teammate.
    InvalidAgent,
    /// No such request for this caller, or a channel the caller is not in.
    NotFound,
    /// Invalid body, or someone asked who is not in the channel.
    InvalidRequest,
    /// The caller is not one of the people asked.
    Forbidden,
    /// The request was already answered another way, or expired.
    NotOpen,
    /// The request is not approved.
    NotApproved,
    /// The request, or its approval, expired.
    Expired,
    /// The approval was already used.
    AlreadyUsed,
    /// The action is not the one approved.
    DangerMismatch,
    /// A dependency is unavailable; retry.
    Unavailable,
}

/// A typed approvals failure.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = AgentApprovalFailure)]
pub struct Failure {
    /// Machine-readable category.
    pub code: FailureCode,
}

fn failure(status: StatusCode, code: FailureCode) -> Response {
    (status, Json(Failure { code })).into_response()
}

/// A domain failure mapped to its status and fixed code.
#[derive(Debug)]
pub struct ApiError(ApprovalError);

impl From<ApprovalError> for ApiError {
    fn from(error: ApprovalError) -> Self {
        Self(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match self.0 {
            ApprovalError::InvalidAgent => (StatusCode::FORBIDDEN, FailureCode::InvalidAgent),
            ApprovalError::NotFound => (StatusCode::NOT_FOUND, FailureCode::NotFound),
            ApprovalError::Invalid => (StatusCode::BAD_REQUEST, FailureCode::InvalidRequest),
            ApprovalError::Forbidden => (StatusCode::FORBIDDEN, FailureCode::Forbidden),
            ApprovalError::NotOpen => (StatusCode::CONFLICT, FailureCode::NotOpen),
            ApprovalError::NotApproved => (StatusCode::CONFLICT, FailureCode::NotApproved),
            ApprovalError::Expired => (StatusCode::CONFLICT, FailureCode::Expired),
            ApprovalError::AlreadyUsed => (StatusCode::CONFLICT, FailureCode::AlreadyUsed),
            ApprovalError::DangerMismatch => (StatusCode::CONFLICT, FailureCode::DangerMismatch),
            ApprovalError::Unavailable => {
                (StatusCode::SERVICE_UNAVAILABLE, FailureCode::Unavailable)
            }
        };
        failure(status, code)
    }
}

struct Unauthorized;

impl IntoResponse for Unauthorized {
    fn into_response(self) -> Response {
        failure(StatusCode::UNAUTHORIZED, FailureCode::Unauthorized)
    }
}

/// Only an agent's own user API key reaches agent routes.
fn agent<A: MacroAuthorizationService>(
    user: MacroAuthorizationExtractor<A, UserOnly>,
) -> Result<MacroUserIdStr<'static>, Unauthorized> {
    if user.authorization.origin != CredentialOrigin::UserApiKey {
        return Err(Unauthorized);
    }
    Ok(user.authorization.macro_user_id)
}

/// Only a person's session reaches card routes.
fn person<A: MacroAuthorizationService>(
    user: MacroAuthorizationExtractor<A, UserOnly>,
) -> Result<MacroUserIdStr<'static>, Unauthorized> {
    if user.authorization.origin != CredentialOrigin::Session {
        return Err(Unauthorized);
    }
    Ok(user.authorization.macro_user_id)
}

fn body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, ApprovalError> {
    body.map(|Json(body)| body)
        .map_err(|_| ApprovalError::Invalid)
}

#[utoipa::path(
    operation_id = "agent_approvals_agent_request",
    post,
    path = "/agent-approvals/agent/requests",
    request_body = ApprovalRequestBody,
    responses(
        (status = 201, body = AgentApprovalState),
        (status = 200, description = "The open request for the same channel, danger and purpose", body = AgentApprovalState),
        (status = 400, body = Failure, description = "`invalid_request`, also when someone asked is not in the channel"),
        (status = 401, body = Failure),
        (status = 403, body = Failure, description = "`invalid_agent`"),
        (status = 404, body = Failure, description = "`not_found` when the agent is not in the channel"),
        (status = 503, body = Failure)
    ),
    tag = "agent_approvals"
)]
/// Ask the people in a channel the agent is in to approve one dangerous action.
pub async fn request<A: MacroAuthorizationService>(
    State(state): State<ApprovalRouterState<A>>,
    user: MacroAuthorizationExtractor<A, UserOnly>,
    payload: Result<Json<ApprovalRequestBody>, JsonRejection>,
) -> Result<Response, Response> {
    let caller = agent(user).map_err(IntoResponse::into_response)?;
    let requested = state
        .service
        .request(&caller, body(payload))
        .await
        .map_err(|error| ApiError(error).into_response())?;
    Ok(match requested {
        Requested::Created(state) => (StatusCode::CREATED, Json(state)).into_response(),
        Requested::Existing(state) => (StatusCode::OK, Json(state)).into_response(),
    })
}

#[utoipa::path(
    operation_id = "agent_approvals_agent_get",
    get,
    path = "/agent-approvals/agent/requests/{request}",
    params(("request" = Uuid, Path)),
    responses(
        (status = 200, body = AgentApprovalState),
        (status = 401, body = Failure),
        (status = 403, body = Failure),
        (status = 404, body = Failure),
        (status = 503, body = Failure)
    ),
    tag = "agent_approvals"
)]
/// This agent's own approval request.
pub async fn agent_request<A: MacroAuthorizationService>(
    State(state): State<ApprovalRouterState<A>>,
    user: MacroAuthorizationExtractor<A, UserOnly>,
    Path(request): Path<Uuid>,
) -> Result<Json<AgentApprovalState>, Response> {
    let caller = agent(user).map_err(IntoResponse::into_response)?;
    state
        .service
        .agent_request(&caller, request)
        .await
        .map(Json)
        .map_err(|error| ApiError(error).into_response())
}

#[utoipa::path(
    operation_id = "agent_approvals_agent_use",
    post,
    path = "/agent-approvals/agent/requests/{request}/use",
    params(("request" = Uuid, Path)),
    request_body = UseApprovalBody,
    responses(
        (status = 200, body = AgentApprovalState, description = "Spent: the agent may take the approved action now, once"),
        (status = 400, body = Failure),
        (status = 401, body = Failure),
        (status = 403, body = Failure),
        (status = 404, body = Failure),
        (status = 409, body = Failure, description = "`not_approved`, `expired`, `already_used` or `danger_mismatch`: do not act"),
        (status = 503, body = Failure)
    ),
    tag = "agent_approvals"
)]
/// Spend this agent's approval right before taking the approved action.
pub async fn use_approval<A: MacroAuthorizationService>(
    State(state): State<ApprovalRouterState<A>>,
    user: MacroAuthorizationExtractor<A, UserOnly>,
    Path(request): Path<Uuid>,
    payload: Result<Json<UseApprovalBody>, JsonRejection>,
) -> Result<Json<AgentApprovalState>, Response> {
    let caller = agent(user).map_err(IntoResponse::into_response)?;
    state
        .service
        .use_approval(&caller, request, body(payload))
        .await
        .map(Json)
        .map_err(|error| ApiError(error).into_response())
}

#[utoipa::path(
    operation_id = "agent_approvals_state",
    get,
    path = "/agent-requests/approvals/{request}",
    params(("request" = Uuid, Path)),
    responses(
        (status = 200, body = ApprovalRequestState),
        (status = 401, body = Failure),
        (status = 404, body = Failure, description = "Also when the viewer is not in the request's channel"),
        (status = 503, body = Failure)
    ),
    tag = "agent_approvals"
)]
/// An agent's approval request, as a person in its channel sees it on its card.
pub async fn state_of<A: MacroAuthorizationService>(
    State(state): State<ApprovalRouterState<A>>,
    user: MacroAuthorizationExtractor<A, UserOnly>,
    Path(request): Path<Uuid>,
) -> Result<Json<ApprovalRequestState>, Response> {
    let viewer = person(user).map_err(IntoResponse::into_response)?;
    state
        .service
        .state(&viewer, request)
        .await
        .map(Json)
        .map_err(|error| ApiError(error).into_response())
}

#[utoipa::path(
    operation_id = "agent_approvals_approve",
    post,
    path = "/agent-requests/approvals/{request}/approve",
    params(("request" = Uuid, Path)),
    responses(
        (status = 200, body = ApprovalRequestState),
        (status = 401, body = Failure),
        (status = 403, body = Failure, description = "`forbidden` when the caller is not one of the people asked"),
        (status = 404, body = Failure),
        (status = 409, body = Failure, description = "`not_open` when it was declined or expired"),
        (status = 503, body = Failure)
    ),
    tag = "agent_approvals"
)]
/// Approve an agent's request: it may take the action once, within the hour.
pub async fn approve<A: MacroAuthorizationService>(
    State(state): State<ApprovalRouterState<A>>,
    user: MacroAuthorizationExtractor<A, UserOnly>,
    Path(request): Path<Uuid>,
) -> Result<Json<ApprovalRequestState>, Response> {
    let viewer = person(user).map_err(IntoResponse::into_response)?;
    state
        .service
        .answer(&viewer, request, Answer::Approve)
        .await
        .map(Json)
        .map_err(|error| ApiError(error).into_response())
}

#[utoipa::path(
    operation_id = "agent_approvals_decline",
    post,
    path = "/agent-requests/approvals/{request}/decline",
    params(("request" = Uuid, Path)),
    responses(
        (status = 200, body = ApprovalRequestState),
        (status = 401, body = Failure),
        (status = 403, body = Failure, description = "`forbidden` when the caller is not one of the people asked"),
        (status = 404, body = Failure),
        (status = 409, body = Failure, description = "`not_open` when it was approved or expired"),
        (status = 503, body = Failure)
    ),
    tag = "agent_approvals"
)]
/// Decline an agent's request.
pub async fn decline<A: MacroAuthorizationService>(
    State(state): State<ApprovalRouterState<A>>,
    user: MacroAuthorizationExtractor<A, UserOnly>,
    Path(request): Path<Uuid>,
) -> Result<Json<ApprovalRequestState>, Response> {
    let viewer = person(user).map_err(IntoResponse::into_response)?;
    state
        .service
        .answer(&viewer, request, Answer::Decline)
        .await
        .map(Json)
        .map_err(|error| ApiError(error).into_response())
}
