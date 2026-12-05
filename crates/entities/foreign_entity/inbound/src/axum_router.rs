//! Axum router for foreign entity endpoints.

#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
};
use model_error_response::ErrorResponse;
use {
    entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::ForeignEntityAccessLevelExtractor,
};
use {
    macro_authorization_core::models::MacroAuthorization,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AnyPrincipal,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
};

use foreign_entity_core::{
    models::{ForeignEntity, ForeignEntityError, ForeignEntityLookupCaller},
    ports::ForeignEntityService,
    service::get_visible_foreign_entity_by_source,
};

/// Router state for authenticated foreign entity operations.
pub struct ForeignEntityRouterState<S, AccessSvc, Auth> {
    service: Arc<S>,
    access_service: Arc<AccessSvc>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<S, AccessSvc, Auth> Clone for ForeignEntityRouterState<S, AccessSvc, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            access_service: self.access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S, AccessSvc, Auth> ForeignEntityRouterState<S, AccessSvc, Auth>
where
    S: ForeignEntityService,
    AccessSvc: EntityAccessService,
{
    /// Create router state from shared service references and authorization state.
    pub fn new(
        service: Arc<S>,
        access_service: Arc<AccessSvc>,
        authorization_state: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            service,
            access_service,
            authorization_state,
        }
    }
}

impl<S, AccessSvc, Auth> FromRef<ForeignEntityRouterState<S, AccessSvc, Auth>> for Arc<AccessSvc> {
    fn from_ref(state: &ForeignEntityRouterState<S, AccessSvc, Auth>) -> Self {
        state.access_service.clone()
    }
}

impl<S, AccessSvc, Auth> FromRef<ForeignEntityRouterState<S, AccessSvc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &ForeignEntityRouterState<S, AccessSvc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Build the authenticated foreign entity router.
///
/// Routes:
/// - `GET /{id}` — get a visible foreign entity by its internal ID.
/// - `GET /by_source/{source}/{*foreign_entity_id}` — get a visible foreign
///   entity by the identifier its source system assigned. The external
///   identifier is a wildcard segment because sources embed slashes in it, for
///   example `owner/repo/pull/12` for `github_pull_request`.
pub fn foreign_entity_router<S, AccessSvc, Auth, T>(
    state: ForeignEntityRouterState<S, AccessSvc, Auth>,
) -> Router<T>
where
    S: ForeignEntityService,
    AccessSvc: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/{id}",
            get(get_foreign_entity_handler::<S, AccessSvc, Auth>),
        )
        .route(
            "/by_source/{source}/{*foreign_entity_id}",
            get(get_foreign_entity_by_source_handler::<S, AccessSvc, Auth>),
        )
        .with_state(state)
}

/// Get a visible foreign entity by its internal ID.
#[utoipa::path(
    get,
    tag = "foreign_entity",
    operation_id = "get_foreign_entity",
    path = "/foreign_entity/{id}",
    params(
        ("id" = uuid::Uuid, Path, description = "Foreign entity ID")
    ),
    responses(
        (status = 200, body = ForeignEntity),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_foreign_entity_handler<S, AccessSvc, Auth>(
    State(state): State<ForeignEntityRouterState<S, AccessSvc, Auth>>,
    access: ForeignEntityAccessLevelExtractor<ViewAccessLevel, AccessSvc, Auth>,
) -> Result<Json<ForeignEntity>, ForeignEntityApiError>
where
    S: ForeignEntityService,
    AccessSvc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let foreign_entity = state
        .service
        .get_foreign_entity(access.entity_access_receipt)
        .await?;

    Ok(Json(foreign_entity))
}

/// Get a visible foreign entity by the identifier its source system assigned.
///
/// `foreign_entity_id` is a wildcard path segment: sources store slashes inside
/// the identifier, for example `owner/repo/pull/12`.
///
/// Authorization matches the by-id route. Internal service callers see every
/// record; an authenticated user sees a record only when they have view access
/// to it, and records they cannot view are reported as `404` so the route never
/// reveals that a mapping exists. Bot tokens are not accepted here — they use
/// the by-id route, which mints a bot-scoped receipt.
#[utoipa::path(
    get,
    tag = "foreign_entity",
    operation_id = "get_foreign_entity_by_source",
    path = "/foreign_entity/by_source/{source}/{foreign_entity_id}",
    params(
        ("source" = String, Path, description = "Foreign entity source, e.g. github_pull_request"),
        (
            "foreign_entity_id" = String,
            Path,
            description = "Identifier assigned by the source system; may contain slashes"
        )
    ),
    responses(
        (status = 200, body = ForeignEntity),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_foreign_entity_by_source_handler<S, AccessSvc, Auth>(
    State(state): State<ForeignEntityRouterState<S, AccessSvc, Auth>>,
    authorization: OptionalMacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path((source, foreign_entity_id)): Path<(String, String)>,
) -> Result<Json<ForeignEntity>, ForeignEntityApiError>
where
    S: ForeignEntityService,
    AccessSvc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let caller = lookup_caller(authorization.authorization.as_ref())?;

    let foreign_entity = get_visible_foreign_entity_by_source(
        state.service.as_ref(),
        state.access_service.as_ref(),
        &caller,
        &source,
        &foreign_entity_id,
    )
    .await?;

    Ok(Json(foreign_entity))
}

/// Resolve the transport credential into the identity the lookup runs as.
fn lookup_caller(
    authorization: Option<&MacroAuthorization>,
) -> Result<ForeignEntityLookupCaller, ForeignEntityError> {
    match authorization {
        Some(MacroAuthorization::User(user)) | Some(MacroAuthorization::Internal(Some(user))) => {
            Ok(ForeignEntityLookupCaller::User(user.macro_user_id.clone()))
        }
        Some(MacroAuthorization::Internal(None)) => Ok(ForeignEntityLookupCaller::Internal),
        Some(MacroAuthorization::Harness(harness)) => Ok(ForeignEntityLookupCaller::User(
            harness.acting_user.macro_user_id.clone(),
        )),
        Some(MacroAuthorization::Bot(_)) | None => Err(ForeignEntityError::Unauthorized),
    }
}

/// HTTP response mapping for foreign entity service errors.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct ForeignEntityApiError(#[from] ForeignEntityError);

impl IntoResponse for ForeignEntityApiError {
    fn into_response(self) -> axum::response::Response {
        let error = self.0;
        let status_code = match &error {
            ForeignEntityError::NotFound(_) | ForeignEntityError::NotFoundForSource { .. } => {
                StatusCode::NOT_FOUND
            }
            ForeignEntityError::Unauthorized => StatusCode::UNAUTHORIZED,
            ForeignEntityError::BadRequest(_) => StatusCode::BAD_REQUEST,
            ForeignEntityError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };

        if status_code.is_server_error() {
            tracing::error!(error=?error, "internal server error");
        }

        let message = match &error {
            ForeignEntityError::Internal(_) => "internal server error".to_string(),
            error => error.to_string(),
        };

        (
            status_code,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}
