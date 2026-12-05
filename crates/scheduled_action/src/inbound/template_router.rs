use std::sync::Arc;

use axum::extract::{FromRef, Path, Query, State, rejection::JsonRejection};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use entity_access::domain::models::OwnerAccessLevel;
use entity_access::domain::ports::EntityAccessService;
use entity_access::inbound::axum_extractors::ScheduledActionAccessExtractor;
use entity_registry::{CreationPrincipalExtractor, NonUserOwners};
use macro_authorization::{
    MacroAuthorizationExtractor, MacroAuthorizationService, MacroAuthorizationState, UserOrInternal,
};
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::domain::models::ActionConfiguration;
use crate::domain::ports::RoutineTemplateService;
use crate::domain::templates::{
    AcceptTemplateUpdate, IgnoreTemplateUpdate, RoutineTemplate, RoutineTemplateUpdate,
    ShareRoutineTemplate,
};
use crate::inbound::axum_router::{
    RoutineLimitErrorBody, ScheduledActionApiError, ScheduledActionResponse,
};

#[cfg(test)]
mod test;

pub struct RoutineTemplateRouterState<T, Svc, Auth> {
    pub service: Arc<T>,
    pub access_service: Arc<Svc>,
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<T, Svc, Auth> Clone for RoutineTemplateRouterState<T, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<T, Svc, Auth> FromRef<RoutineTemplateRouterState<T, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &RoutineTemplateRouterState<T, Svc, Auth>) -> Self {
        Arc::clone(&state.access_service)
    }
}

impl<T, Svc, Auth> FromRef<RoutineTemplateRouterState<T, Svc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &RoutineTemplateRouterState<T, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Let the domain apply the rollout to the creation principal; a team bot
/// without an acting user has no enabled user rollout.
impl<T, Svc, Auth> FromRef<RoutineTemplateRouterState<T, Svc, Auth>> for NonUserOwners {
    fn from_ref(_state: &RoutineTemplateRouterState<T, Svc, Auth>) -> Self {
        NonUserOwners::Enabled
    }
}

pub fn routine_template_router<T, Svc, Auth, St>(
    state: RoutineTemplateRouterState<T, Svc, Auth>,
) -> Router<St>
where
    T: RoutineTemplateService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    St: Send + Sync,
{
    Router::new()
        .route(
            "/scheduled-actions/{id}/template",
            put(share_template::<T, Svc, Auth>)
                .get(get_template::<T, Svc, Auth>)
                .delete(unshare_template::<T, Svc, Auth>),
        )
        .route(
            "/scheduled-actions/{id}/template/activate",
            post(activate_template::<T, Svc, Auth>),
        )
        .route(
            "/scheduled-actions/{id}/template-update",
            get(get_template_update::<T, Svc, Auth>),
        )
        .route(
            "/scheduled-actions/{id}/template-update/ignore",
            post(ignore_template_update::<T, Svc, Auth>),
        )
        .route(
            "/scheduled-actions/{id}/template-update/accept",
            post(accept_template_update::<T, Svc, Auth>),
        )
        .with_state(state)
}

#[utoipa::path(
    put,
    path = "/scheduled-actions/{id}/template",
    tag = "scheduled actions",
    operation_id = "share_scheduled_action_template",
    params(("id" = String, Path, description = "ID of the routine to share")),
    request_body = ShareRoutineTemplate,
    responses(
        (status = 200, body = RoutineTemplate),
        (status = 400, body = String),
        (status = 401, body = String),
        (status = 404, body = String),
        (status = 500, body = String),
    )
)]
pub async fn share_template<T, Svc, Auth>(
    State(state): State<RoutineTemplateRouterState<T, Svc, Auth>>,
    ScheduledActionAccessExtractor {
        entity_access_receipt,
        ..
    }: ScheduledActionAccessExtractor<OwnerAccessLevel, Svc, Auth>,
    body: Result<Json<ShareRoutineTemplate>, JsonRejection>,
) -> Result<Json<RoutineTemplate>, ScheduledActionApiError>
where
    T: RoutineTemplateService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let Json(req) = body.map_err(ScheduledActionApiError::InvalidRequest)?;
    let template = state
        .service
        .share_template(entity_access_receipt, req)
        .await?;
    Ok(Json(template))
}

#[utoipa::path(
    delete,
    path = "/scheduled-actions/{id}/template",
    tag = "scheduled actions",
    operation_id = "unshare_scheduled_action_template",
    params(("id" = String, Path, description = "ID of the shared routine")),
    responses(
        (status = 204),
        (status = 401, body = String),
        (status = 404, body = String),
        (status = 500, body = String),
    )
)]
pub async fn unshare_template<T, Svc, Auth>(
    State(state): State<RoutineTemplateRouterState<T, Svc, Auth>>,
    ScheduledActionAccessExtractor {
        entity_access_receipt,
        ..
    }: ScheduledActionAccessExtractor<OwnerAccessLevel, Svc, Auth>,
) -> Result<StatusCode, ScheduledActionApiError>
where
    T: RoutineTemplateService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    state
        .service
        .unshare_template(entity_access_receipt)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/scheduled-actions/{id}/template",
    tag = "scheduled actions",
    operation_id = "get_scheduled_action_template",
    params(("id" = String, Path, description = "ID of the shared routine")),
    responses(
        (status = 200, body = RoutineTemplate),
        (status = 401, body = String),
        (status = 404, body = String, description = "The routine is not shared"),
        (status = 500, body = String),
    )
)]
pub async fn get_template<T, Svc, Auth>(
    State(state): State<RoutineTemplateRouterState<T, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Path(id): Path<Uuid>,
) -> Result<Json<RoutineTemplate>, ScheduledActionApiError>
where
    T: RoutineTemplateService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .get_template(&user.authorization.user.macro_user_id, id)
            .await?,
    ))
}

/// Which version of the template the activator's routine was made from.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ActivateTemplateQuery {
    /// The template version the body was built from, recorded on the new
    /// routine so a newer one is still offered as an update. The template's
    /// current version when absent; 400 outside 1 to the current version.
    #[serde(default)]
    pub version: Option<i64>,
}

#[utoipa::path(
    post,
    path = "/scheduled-actions/{id}/template/activate",
    tag = "scheduled actions",
    operation_id = "activate_scheduled_action_template",
    params(
        ("id" = String, Path, description = "ID of the shared routine"),
        ActivateTemplateQuery,
    ),
    request_body = ActionConfiguration,
    responses(
        (status = 201, body = ScheduledActionResponse),
        (status = 400, body = String),
        (status = 401, body = String),
        (status = 402, body = RoutineLimitErrorBody, description = "The owner's plan allows no more active routines"),
        (status = 403, body = String),
        (status = 404, body = String, description = "The routine is not shared"),
        (status = 500, body = String),
    )
)]
pub async fn activate_template<T, Svc, Auth>(
    State(state): State<RoutineTemplateRouterState<T, Svc, Auth>>,
    Path(id): Path<Uuid>,
    Query(query): Query<ActivateTemplateQuery>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    user: Result<
        macro_authorization::MacroAuthorizationExtractor<Auth, macro_authorization::UserOrInternal>,
        macro_authorization::MacroAuthorizationRejection,
    >,
    headers: axum::http::HeaderMap,
    body: Result<Json<ActionConfiguration>, JsonRejection>,
) -> Result<impl IntoResponse, ScheduledActionApiError>
where
    T: RoutineTemplateService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let Json(req) = body.map_err(ScheduledActionApiError::InvalidRequest)?;
    let requester = crate::inbound::axum_router::requester(
        user.as_ref().ok().map(|user| &user.authorization),
        &headers,
    );
    let created = state
        .service
        .activate_template(&principal, id, req, query.version, requester)
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(ScheduledActionResponse::from(created)),
    ))
}

/// The update waiting for a routine activated from a template, if any.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RoutineTemplateUpdateResponse {
    /// Null when the routine wasn't activated from a template, its template
    /// is no longer shared, or the owner accepted or ignored its version.
    pub update: Option<RoutineTemplateUpdate>,
}

#[utoipa::path(
    get,
    path = "/scheduled-actions/{id}/template-update",
    tag = "scheduled actions",
    operation_id = "get_scheduled_action_template_update",
    params(("id" = String, Path, description = "ID of the owner's routine")),
    responses(
        (status = 200, body = RoutineTemplateUpdateResponse),
        (status = 401, body = String),
        (status = 404, body = String),
        (status = 500, body = String),
    )
)]
pub async fn get_template_update<T, Svc, Auth>(
    State(state): State<RoutineTemplateRouterState<T, Svc, Auth>>,
    ScheduledActionAccessExtractor {
        entity_access_receipt,
        ..
    }: ScheduledActionAccessExtractor<OwnerAccessLevel, Svc, Auth>,
) -> Result<Json<RoutineTemplateUpdateResponse>, ScheduledActionApiError>
where
    T: RoutineTemplateService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let update = state.service.template_update(entity_access_receipt).await?;
    Ok(Json(RoutineTemplateUpdateResponse { update }))
}

#[utoipa::path(
    post,
    path = "/scheduled-actions/{id}/template-update/ignore",
    tag = "scheduled actions",
    operation_id = "ignore_scheduled_action_template_update",
    params(("id" = String, Path, description = "ID of the owner's routine")),
    request_body = IgnoreTemplateUpdate,
    responses(
        (status = 204),
        (status = 400, body = String, description = "The template has no such version"),
        (status = 401, body = String),
        (status = 404, body = String, description = "The routine has no shared template"),
        (status = 500, body = String),
    )
)]
pub async fn ignore_template_update<T, Svc, Auth>(
    State(state): State<RoutineTemplateRouterState<T, Svc, Auth>>,
    ScheduledActionAccessExtractor {
        entity_access_receipt,
        ..
    }: ScheduledActionAccessExtractor<OwnerAccessLevel, Svc, Auth>,
    body: Result<Json<IgnoreTemplateUpdate>, JsonRejection>,
) -> Result<StatusCode, ScheduledActionApiError>
where
    T: RoutineTemplateService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let Json(req) = body.map_err(ScheduledActionApiError::InvalidRequest)?;
    state
        .service
        .ignore_template_update(entity_access_receipt, req)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/scheduled-actions/{id}/template-update/accept",
    tag = "scheduled actions",
    operation_id = "accept_scheduled_action_template_update",
    params(("id" = String, Path, description = "ID of the owner's routine")),
    request_body = AcceptTemplateUpdate,
    responses(
        (status = 200, body = ScheduledActionResponse),
        (status = 400, body = String, description = "The template has no such version, or the routine is invalid"),
        (status = 401, body = String),
        (status = 402, body = RoutineLimitErrorBody, description = "The owner's plan allows no more active routines"),
        (status = 404, body = String, description = "The routine has no shared template"),
        (status = 409, body = String, description = "Configuration changed or execution is active"),
        (status = 500, body = String),
    )
)]
pub async fn accept_template_update<T, Svc, Auth>(
    State(state): State<RoutineTemplateRouterState<T, Svc, Auth>>,
    ScheduledActionAccessExtractor {
        entity_access_receipt,
        ..
    }: ScheduledActionAccessExtractor<OwnerAccessLevel, Svc, Auth>,
    user: Result<
        MacroAuthorizationExtractor<Auth, UserOrInternal>,
        macro_authorization::MacroAuthorizationRejection,
    >,
    headers: axum::http::HeaderMap,
    body: Result<Json<AcceptTemplateUpdate>, JsonRejection>,
) -> Result<Json<ScheduledActionResponse>, ScheduledActionApiError>
where
    T: RoutineTemplateService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let Json(req) = body.map_err(ScheduledActionApiError::InvalidRequest)?;
    let requester = crate::inbound::axum_router::requester(
        user.as_ref().ok().map(|user| &user.authorization),
        &headers,
    );
    let updated = state
        .service
        .accept_template_update(entity_access_receipt, req, requester)
        .await?;
    Ok(Json(ScheduledActionResponse::from(updated)))
}
