//! Handler for deleting an initiative.

use axum::{Json, extract::State};
use entity_access_core::models::OwnerAccessLevel;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::InitiativeAccessExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{AnyPrincipal, MacroAuthorizationExtractor};
use model_error_response::ErrorResponse;

use super::{GenericSuccessResponse, InitiativeIdParams, InitiativeRouterState};
use project_core::{models::InitiativeError, ports::InitiativeService};

/// Delete the initiative the caller owns. The delete purges it, so an
/// account manager may not.
#[utoipa::path(
    delete,
    tag = "initiative",
    operation_id = "delete_initiative",
    path = "/initiatives/{initiative_id}",
    params(InitiativeIdParams),
    responses(
        (status = 200, body = GenericSuccessResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, description = "Missing or invalid credentials", body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn delete_initiative_handler<S, Eas, Auth>(
    State(state): State<InitiativeRouterState<S, Eas, Auth>>,
    access: InitiativeAccessExtractor<OwnerAccessLevel, Eas, Auth>,
    principal: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
) -> Result<Json<GenericSuccessResponse>, InitiativeError>
where
    S: InitiativeService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    macro_authorization_inbound::refuse_account_manager_principal(&principal.authorization)
        .map_err(|refused| InitiativeError::Forbidden(refused.message.into_owned()))?;
    state.service.delete(access.entity_access_receipt).await?;
    Ok(Json(GenericSuccessResponse { success: true }))
}

pub(super) async fn delete_initiative_handler_route<S, Eas, Auth>(
    State(state): State<InitiativeRouterState<S, Eas, Auth>>,
    access: InitiativeAccessExtractor<OwnerAccessLevel, Eas, Auth>,
    principal: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
) -> Result<Json<GenericSuccessResponse>, super::InitiativeApiError>
where
    S: InitiativeService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    delete_initiative_handler::<S, Eas, Auth>(State(state), access, principal)
        .await
        .map_err(Into::into)
}
