//! What routines and their runs spent on AI, for their owner.

use std::sync::Arc;

use axum::extract::{FromRef, Query, State, rejection::JsonRejection};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use entity_access_core::models::OwnerAccessLevel;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::ScheduledActionAccessExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    MacroAuthorizationExtractor, MacroAuthorizationState, UserOrInternal,
};
use macro_uuid::Uuid;
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

use crate::axum_router::ScheduledActionApiError;
use scheduled_action_core::ports::RoutineUsageService;
use scheduled_action_core::usage::{
    RoutineUsageSummary, RoutinesUsage, RunUsage, UsageRequestError, UsageWindow,
};

pub struct RoutineUsageRouterState<U, Svc, Auth> {
    pub service: Arc<U>,
    pub access_service: Arc<Svc>,
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<U, Svc, Auth> Clone for RoutineUsageRouterState<U, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<U, Svc, Auth> FromRef<RoutineUsageRouterState<U, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &RoutineUsageRouterState<U, Svc, Auth>) -> Self {
        Arc::clone(&state.access_service)
    }
}

impl<U, Svc, Auth> FromRef<RoutineUsageRouterState<U, Svc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &RoutineUsageRouterState<U, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

pub fn routine_usage_router<U, Svc, Auth, St>(
    state: RoutineUsageRouterState<U, Svc, Auth>,
) -> Router<St>
where
    U: RoutineUsageService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    St: Send + Sync,
{
    Router::new()
        .route(
            "/scheduled-actions/usage",
            post(routines_usage::<U, Svc, Auth>),
        )
        .route(
            "/scheduled-actions/{id}/usage",
            get(routine_usage::<U, Svc, Auth>),
        )
        .route(
            "/scheduled-actions/{id}/runs/usage",
            post(run_usage::<U, Svc, Auth>),
        )
        .with_state(state)
}

/// The runs to read, at most 100 distinct ids; a repeated id is read once.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunUsageRequest {
    #[schema(value_type = Vec<String>)]
    pub runs: Vec<Uuid>,
}

#[utoipa::path(
    post,
    path = "/scheduled-actions/{id}/runs/usage",
    tag = "scheduled actions",
    operation_id = "get_scheduled_action_run_usage",
    params(("id" = String, Path, description = "ID of the routine")),
    request_body = RunUsageRequest,
    responses(
        (status = 200, body = Vec<RunUsage>, description = "Each distinct run asked for, in the order first asked"),
        (status = 400, body = String),
        (status = 401, body = String, description = "Not signed in, or not the routine's owner"),
        (status = 404, body = String, description = "No such routine"),
        (status = 500, body = String),
    )
)]
pub async fn run_usage<U, Svc, Auth>(
    State(state): State<RoutineUsageRouterState<U, Svc, Auth>>,
    ScheduledActionAccessExtractor {
        entity_access_receipt,
        ..
    }: ScheduledActionAccessExtractor<OwnerAccessLevel, Svc, Auth>,
    body: Result<Json<RunUsageRequest>, JsonRejection>,
) -> Result<Json<Vec<RunUsage>>, ScheduledActionApiError>
where
    U: RoutineUsageService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let Json(request) = body.map_err(ScheduledActionApiError::InvalidRequest)?;
    Ok(Json(
        state
            .service
            .run_usage(entity_access_receipt, request.runs)
            .await?,
    ))
}

#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct RoutineUsageQuery {
    /// Start of the window; the routine's creation when absent.
    #[param(value_type = Option<String>, format = DateTime)]
    pub from: Option<DateTime<Utc>>,
    /// End of the window, exclusive; now when absent.
    #[param(value_type = Option<String>, format = DateTime)]
    pub to: Option<DateTime<Utc>>,
    /// IANA time zone the days are counted in; UTC when absent.
    pub time_zone: Option<String>,
}

#[utoipa::path(
    get,
    path = "/scheduled-actions/{id}/usage",
    tag = "scheduled actions",
    operation_id = "get_scheduled_action_usage",
    params(("id" = String, Path, description = "ID of the routine"), RoutineUsageQuery),
    responses(
        (status = 200, body = RoutineUsageSummary),
        (status = 400, body = String),
        (status = 401, body = String, description = "Not signed in, or not the routine's owner"),
        (status = 404, body = String, description = "No such routine"),
        (status = 500, body = String),
    )
)]
pub async fn routine_usage<U, Svc, Auth>(
    State(state): State<RoutineUsageRouterState<U, Svc, Auth>>,
    ScheduledActionAccessExtractor {
        entity_access_receipt,
        ..
    }: ScheduledActionAccessExtractor<OwnerAccessLevel, Svc, Auth>,
    Query(query): Query<RoutineUsageQuery>,
) -> Result<Json<RoutineUsageSummary>, ScheduledActionApiError>
where
    U: RoutineUsageService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let time_zone = match query.time_zone.as_deref() {
        None => chrono_tz::UTC,
        Some(name) => name
            .parse::<chrono_tz::Tz>()
            .map_err(|_| anyhow::Error::from(UsageRequestError::UnknownTimeZone))?,
    };
    let window = UsageWindow {
        from: query.from.unwrap_or(DateTime::<Utc>::MIN_UTC),
        to: query.to.unwrap_or_else(Utc::now),
    };
    Ok(Json(
        state
            .service
            .routine_usage(entity_access_receipt, window, time_zone)
            .await?,
    ))
}

/// The routines to read, at most 50 distinct ids, and since when: no
/// earlier than 31 days ago.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoutinesUsageRequest {
    #[schema(value_type = Vec<String>)]
    pub routines: Vec<Uuid>,
    #[schema(value_type = String, format = DateTime)]
    pub since: DateTime<Utc>,
}

#[utoipa::path(
    post,
    path = "/scheduled-actions/usage",
    tag = "scheduled actions",
    operation_id = "list_scheduled_actions_usage",
    request_body = RoutinesUsageRequest,
    responses(
        (status = 200, body = RoutinesUsage, description = "Routines the caller doesn't own are left out"),
        (status = 400, body = String),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
pub async fn routines_usage<U, Svc, Auth>(
    State(state): State<RoutineUsageRouterState<U, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    body: Result<Json<RoutinesUsageRequest>, JsonRejection>,
) -> Result<Json<RoutinesUsage>, ScheduledActionApiError>
where
    U: RoutineUsageService,
    Auth: MacroAuthorizationService,
{
    let Json(request) = body.map_err(ScheduledActionApiError::InvalidRequest)?;
    Ok(Json(
        state
            .service
            .routines_usage(
                &user.authorization.user.macro_user_id,
                request.routines,
                request.since,
            )
            .await?,
    ))
}
