//! Handler for updating an initiative.

use axum::{Json, extract::State};
use entity_access_core::models::EditAccessLevel;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::InitiativeAccessExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{AnyPrincipal, OptionalMacroAuthorizationExtractor};
use model_error_response::ErrorResponse;

use super::{InitiativeIdParams, InitiativeRouterState};
use project_core::{
    models::{InitiativeDetail, InitiativeError, UpdateInitiativeRequest},
    ports::InitiativeService,
};

/// Update fields the caller can edit.
#[utoipa::path(
    patch,
    tag = "initiative",
    operation_id = "update_initiative",
    path = "/initiatives/{initiative_id}",
    params(InitiativeIdParams),
    request_body = UpdateInitiativeRequest,
    responses(
        (status = 200, body = InitiativeDetail),
        (status = 400, body = ErrorResponse),
        (status = 401, description = "Missing or invalid credentials", body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 422, description = "Name exceeds the maximum length", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn update_initiative_handler<S, Eas, Auth>(
    State(state): State<InitiativeRouterState<S, Eas, Auth>>,
    access: InitiativeAccessExtractor<EditAccessLevel, Eas, Auth>,
    principal: OptionalMacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Json(request): Json<UpdateInitiativeRequest>,
) -> Result<Json<InitiativeDetail>, InitiativeError>
where
    S: InitiativeService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    // A scoped session shares nothing; this route's path can't say whether
    // its body does. The link share is a column the grant writers never see;
    // member changes are checked where their grants are written.
    agent_attribution::context::refuse_sharing(request.share_permission.is_some())
        .map_err(|refused| InitiativeError::Forbidden(refused.to_string()))?;
    // A public link outlasts an account manager's access and reaches anybody.
    if request
        .share_permission
        .as_ref()
        .is_some_and(|share| share.opens_public_link())
        && let Some(principal) = &principal.authorization
    {
        macro_authorization_inbound::refuse_account_manager_principal(principal)
            .map_err(|refused| InitiativeError::Forbidden(refused.message.into_owned()))?;
    }
    let detail = state
        .service
        .update(access.entity_access_receipt, request)
        .await?;
    Ok(Json(detail))
}

pub(super) async fn update_initiative_handler_route<S, Eas, Auth>(
    State(state): State<InitiativeRouterState<S, Eas, Auth>>,
    access: InitiativeAccessExtractor<EditAccessLevel, Eas, Auth>,
    principal: OptionalMacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Json(request): Json<UpdateInitiativeRequest>,
) -> Result<Json<InitiativeDetail>, super::InitiativeApiError>
where
    S: InitiativeService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    update_initiative_handler::<S, Eas, Auth>(State(state), access, principal, Json(request))
        .await
        .map_err(Into::into)
}
