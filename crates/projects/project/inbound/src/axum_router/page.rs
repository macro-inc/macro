//! Handler for filtered, paged initiative reads with properties and progress.

use axum::{
    Json,
    extract::{Query, State},
};
use entity_access_core::ports::EntityAccessService;
use model_error_response::ErrorResponse;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use super::InitiativeRouterState;
use project_core::{
    models::InitiativeError,
    ports::InitiativeService,
    reads::{InitiativePage, InitiativePageRequest},
};

/// Page the initiatives the caller can view, filtered by name and canonical properties,
/// with each row's properties and progress over the tasks the caller can view.
#[utoipa::path(
    get,
    tag = "initiative",
    operation_id = "page_initiatives",
    path = "/initiatives/page",
    params(InitiativePageRequest),
    responses(
        (status = 200, body = InitiativePage),
        (status = 400, body = ErrorResponse),
        (status = 401, description = "Missing or invalid credentials", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn page_initiatives_handler<S, Eas, Auth>(
    State(state): State<InitiativeRouterState<S, Eas, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Query(request): Query<InitiativePageRequest>,
) -> Result<Json<InitiativePage>, InitiativeError>
where
    S: InitiativeService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let page = state
        .service
        .page(&user.authorization.user.macro_user_id, request)
        .await?;
    Ok(Json(page))
}

pub(super) async fn page_initiatives_handler_route<S, Eas, Auth>(
    State(state): State<InitiativeRouterState<S, Eas, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Query(request): Query<InitiativePageRequest>,
) -> Result<Json<InitiativePage>, super::InitiativeApiError>
where
    S: InitiativeService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    page_initiatives_handler::<S, Eas, Auth>(State(state), user, Query(request))
        .await
        .map_err(Into::into)
}
