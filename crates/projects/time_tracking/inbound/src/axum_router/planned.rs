//! Planned session routes, merged into the time tracking router at `/time`.
//!
//! A task's routes mint a view or edit receipt for it; a session's routes
//! pass the authenticated user, and the domain answers not found for a
//! session that is not theirs.

#[cfg(test)]
mod test;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use entity_access_core::ports::EntityAccessService;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::MacroAuthorizationExtractor;
use macro_authorization_inbound::UserOnly;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use tracing::Level;
use uuid::Uuid;

use super::{TaskPathParams, TimeTrackingApiError, TimeTrackingRouterState, task_receipt};
use time_tracking_core::{
    models::{LoggedTime, TimeTrackingError, parse_time_zone},
    planned::{
        LogPlannedSession, NewPlannedSession, PlannedSession, PlannedSessionCursor,
        PlannedSessionPage, PlannedSessionPageRequest, PlannedSessions, SessionRange,
    },
    service::planned::PlannedSessionService,
};

/// Path params naming a planned session.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Path)]
pub struct PlannedSessionPathParams {
    /// The session's id.
    pub session_id: Uuid,
}

/// The span whose overlapping sessions to list.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
pub struct ListPlannedSessionsQuery {
    /// The span's first instant, RFC 3339.
    pub from: DateTime<Utc>,
    /// The instant after its last, RFC 3339; at most 62 days after `from`.
    pub to: DateTime<Utc>,
}

/// Which page of the caller's sessions on a task to list.
#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
pub struct ListTaskPlannedSessionsQuery {
    /// Sessions per page, 1 to 200; 50 when omitted.
    #[param(minimum = 1, maximum = 200)]
    pub limit: Option<u8>,
    /// The `startsAt` of the previous page's `nextCursor`.
    pub cursor_starts_at: Option<DateTime<Utc>>,
    /// The `id` of the previous page's `nextCursor`.
    pub cursor_id: Option<Uuid>,
}

/// Work to plan on a task.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanTimeRequest {
    /// A UUIDv7 chosen by the client, so a retry plans once; generated when omitted.
    #[serde(default)]
    pub id: Option<Uuid>,
    /// When the work is to start; kept to the minute.
    pub starts_at: DateTime<Utc>,
    /// When it is to end, 1 minute to 24 hours after the start.
    pub ends_at: DateTime<Utc>,
}

/// A planned session's new span.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdatePlannedSessionRequest {
    /// The new start; kept to the minute.
    pub starts_at: DateTime<Utc>,
    /// The new end, 1 minute to 24 hours after the start.
    pub ends_at: DateTime<Utc>,
}

/// How to log a planned session.
#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogPlannedSessionRequest {
    /// IANA zone whose calendar day the entry takes, from the session's start; UTC when omitted.
    #[serde(default)]
    pub time_zone: Option<String>,
    /// What the time was spent on, up to 2000 characters.
    #[serde(default)]
    pub note: Option<String>,
}

/// The caller's planned sessions overlapping a span, earliest start first.
#[utoipa::path(
    get,
    tag = "time_tracking",
    operation_id = "list_planned_sessions",
    path = "/time/planned",
    params(ListPlannedSessionsQuery),
    responses(
        (status = 401, body = ErrorResponse),
        (status = 200, body = PlannedSessions),
        (status = 400, body = TimeTrackingApiError),
        (status = 500, body = TimeTrackingApiError),
    )
)]
#[tracing::instrument(skip_all, err(level = Level::INFO))]
pub async fn list_planned_sessions_handler<S, Eas, Auth>(
    State(state): State<TimeTrackingRouterState<S, Eas, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Query(query): Query<ListPlannedSessionsQuery>,
) -> Result<Json<PlannedSessions>, TimeTrackingApiError>
where
    S: PlannedSessionService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let range = SessionRange::new(query.from, query.to)?;
    let sessions = state
        .service
        .sessions_between(&user.authorization.macro_user_id, range)
        .await?;
    Ok(Json(sessions))
}

/// One of the caller's planned sessions.
#[utoipa::path(
    get,
    tag = "time_tracking",
    operation_id = "get_planned_session",
    path = "/time/planned/{session_id}",
    params(PlannedSessionPathParams),
    responses(
        (status = 401, body = ErrorResponse),
        (status = 200, body = PlannedSession),
        (status = 404, body = TimeTrackingApiError),
        (status = 500, body = TimeTrackingApiError),
    )
)]
#[tracing::instrument(skip_all, err(level = Level::INFO))]
pub async fn get_planned_session_handler<S, Eas, Auth>(
    State(state): State<TimeTrackingRouterState<S, Eas, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(params): Path<PlannedSessionPathParams>,
) -> Result<Json<PlannedSession>, TimeTrackingApiError>
where
    S: PlannedSessionService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let session = state
        .service
        .session(&user.authorization.macro_user_id, params.session_id)
        .await?;
    Ok(Json(session))
}

/// The caller's planned sessions on a task, earliest start first.
#[utoipa::path(
    get,
    tag = "time_tracking",
    operation_id = "list_task_planned_sessions",
    path = "/time/tasks/{task_id}/planned",
    params(TaskPathParams, ListTaskPlannedSessionsQuery),
    responses(
        (status = 401, body = ErrorResponse),
        (status = 200, body = PlannedSessionPage),
        (status = 400, body = TimeTrackingApiError),
        (status = 403, body = TimeTrackingApiError),
        (status = 404, body = TimeTrackingApiError),
        (status = 500, body = TimeTrackingApiError),
        (status = 503, body = TimeTrackingApiError),
    )
)]
#[tracing::instrument(skip_all, err(level = Level::INFO))]
pub async fn list_task_planned_sessions_handler<S, Eas, Auth>(
    State(state): State<TimeTrackingRouterState<S, Eas, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(params): Path<TaskPathParams>,
    Query(query): Query<ListTaskPlannedSessionsQuery>,
) -> Result<Json<PlannedSessionPage>, TimeTrackingApiError>
where
    S: PlannedSessionService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let after = match (query.cursor_starts_at, query.cursor_id) {
        (None, None) => None,
        (Some(starts_at), Some(id)) => Some(PlannedSessionCursor { starts_at, id }),
        _ => {
            return Err(TimeTrackingError::InvalidInput(
                "give both cursorStartsAt and cursorId, or neither".to_string(),
            )
            .into());
        }
    };
    let receipt = task_receipt(&*state.entity_access_service, &user, &params.task_id).await?;
    let page = state
        .service
        .task_sessions(
            &receipt,
            PlannedSessionPageRequest {
                limit: query.limit,
                after,
                from: None,
            },
        )
        .await?;
    Ok(Json(page))
}

/// Plan work on a task over a span. Resending the same `id` returns the stored session.
#[utoipa::path(
    post,
    tag = "time_tracking",
    operation_id = "plan_time",
    path = "/time/tasks/{task_id}/planned",
    params(TaskPathParams),
    request_body = PlanTimeRequest,
    responses(
        (status = 401, body = ErrorResponse),
        (status = 200, body = PlannedSession),
        (status = 400, body = TimeTrackingApiError),
        (status = 403, body = TimeTrackingApiError),
        (status = 404, body = TimeTrackingApiError),
        (status = 409, body = TimeTrackingApiError),
        (status = 500, body = TimeTrackingApiError),
        (status = 503, body = TimeTrackingApiError),
    )
)]
#[tracing::instrument(skip_all, err(level = Level::INFO))]
pub async fn plan_time_handler<S, Eas, Auth>(
    State(state): State<TimeTrackingRouterState<S, Eas, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(params): Path<TaskPathParams>,
    Json(request): Json<PlanTimeRequest>,
) -> Result<Json<PlannedSession>, TimeTrackingApiError>
where
    S: PlannedSessionService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let receipt = task_receipt(&*state.entity_access_service, &user, &params.task_id).await?;
    let session = state
        .service
        .plan_session(
            &receipt,
            NewPlannedSession {
                id: request.id,
                starts_at: request.starts_at,
                ends_at: request.ends_at,
            },
        )
        .await?;
    Ok(Json(session))
}

/// Move or resize one's own planned session.
#[utoipa::path(
    patch,
    tag = "time_tracking",
    operation_id = "update_planned_session",
    path = "/time/planned/{session_id}",
    params(PlannedSessionPathParams),
    request_body = UpdatePlannedSessionRequest,
    responses(
        (status = 401, body = ErrorResponse),
        (status = 200, body = PlannedSession),
        (status = 400, body = TimeTrackingApiError),
        (status = 404, body = TimeTrackingApiError),
        (status = 500, body = TimeTrackingApiError),
        (status = 503, body = TimeTrackingApiError),
    )
)]
#[tracing::instrument(skip_all, err(level = Level::INFO))]
pub async fn update_planned_session_handler<S, Eas, Auth>(
    State(state): State<TimeTrackingRouterState<S, Eas, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(params): Path<PlannedSessionPathParams>,
    Json(request): Json<UpdatePlannedSessionRequest>,
) -> Result<Json<PlannedSession>, TimeTrackingApiError>
where
    S: PlannedSessionService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let session = state
        .service
        .move_session(
            &user.authorization.macro_user_id,
            params.session_id,
            request.starts_at,
            request.ends_at,
        )
        .await?;
    Ok(Json(session))
}

/// Remove one's own planned session.
#[utoipa::path(
    delete,
    tag = "time_tracking",
    operation_id = "delete_planned_session",
    path = "/time/planned/{session_id}",
    params(PlannedSessionPathParams),
    responses(
        (status = 401, body = ErrorResponse),
        (status = 204),
        (status = 404, body = TimeTrackingApiError),
        (status = 500, body = TimeTrackingApiError),
        (status = 503, body = TimeTrackingApiError),
    )
)]
#[tracing::instrument(skip_all, err(level = Level::INFO))]
pub async fn delete_planned_session_handler<S, Eas, Auth>(
    State(state): State<TimeTrackingRouterState<S, Eas, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(params): Path<PlannedSessionPathParams>,
) -> Result<StatusCode, TimeTrackingApiError>
where
    S: PlannedSessionService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    state
        .service
        .remove_session(&user.authorization.macro_user_id, params.session_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Log one's own started planned session as an entry of the same span. The
/// session goes and the entry keeps its id; logging it again returns that entry.
#[utoipa::path(
    post,
    tag = "time_tracking",
    operation_id = "log_planned_session",
    path = "/time/planned/{session_id}/log",
    params(PlannedSessionPathParams),
    request_body = LogPlannedSessionRequest,
    responses(
        (status = 401, body = ErrorResponse),
        (status = 200, body = LoggedTime),
        (status = 400, body = TimeTrackingApiError),
        (status = 403, body = TimeTrackingApiError),
        (status = 404, body = TimeTrackingApiError),
        (status = 409, body = TimeTrackingApiError),
        (status = 500, body = TimeTrackingApiError),
        (status = 503, body = TimeTrackingApiError),
    )
)]
#[tracing::instrument(skip_all, err(level = Level::INFO))]
pub async fn log_planned_session_handler<S, Eas, Auth>(
    State(state): State<TimeTrackingRouterState<S, Eas, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(params): Path<PlannedSessionPathParams>,
    Json(request): Json<LogPlannedSessionRequest>,
) -> Result<Json<LoggedTime>, TimeTrackingApiError>
where
    S: PlannedSessionService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let log = LogPlannedSession {
        time_zone: parse_time_zone(request.time_zone.as_deref())?,
        note: request.note,
    };
    let logged = state
        .service
        .log_session(&user.authorization.macro_user_id, params.session_id, log)
        .await?;
    Ok(Json(logged))
}
