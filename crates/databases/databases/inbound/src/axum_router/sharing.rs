//! Transport for the native database sharing dialog.

use super::*;
use databases_core::sharing::DatabaseSharingService;
use entity_access_core::models::OwnerAccessLevel;
use permissions_types::share_permission::{SharePermissionV2, UpdateSharePermissionRequestV2};

/// Read recipients and the team share for a database owned by the caller.
/// Link sharing is always `null`: databases do not support it.
#[utoipa::path(get, tag = "databases", operation_id = "get_database_permissions",
    path = "/databases/{id}/permissions", params(("id" = Uuid, Path)),
    responses((status = 200, body = SharePermissionV2), (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse), (status = 404, body = ErrorResponse), (status = 500, body = ErrorResponse)))]
#[tracing::instrument(err, skip_all)]
pub async fn get_permissions_handler<Service, EntityAccess, Authorization>(
    access: DatabaseAccessLevelExtractor<OwnerAccessLevel, EntityAccess, Authorization>,
    State(state): State<DatabasesRouterState<Service, EntityAccess, Authorization>>,
) -> Result<Json<SharePermissionV2>, DatabaseApiError>
where
    Service: DatabasesService + DatabaseSharingService,
    EntityAccess: EntityAccessService,
    Authorization: MacroAuthorizationService,
{
    state
        .service
        .share_permissions(access.entity_access_receipt)
        .await
        .map(Json)
        .map_err(Into::into)
}

/// Update channel recipients and the team share after proving database
/// ownership. Turning on link sharing is refused; ownership cannot be
/// changed here. Only the actual owner may change the team share, and a 409
/// means sharing changed since the request was authorized.
#[utoipa::path(patch, tag = "databases", operation_id = "update_database_permissions",
    path = "/databases/{id}/permissions", params(("id" = Uuid, Path)),
    request_body = UpdateSharePermissionRequestV2,
    responses((status = 200, body = SharePermissionV2), (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse), (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse)))]
#[tracing::instrument(err(Debug), skip_all)]
pub async fn update_permissions_handler<Service, EntityAccess, Authorization>(
    access: DatabaseAccessLevelExtractor<OwnerAccessLevel, EntityAccess, Authorization>,
    principal: macro_authorization_inbound::MacroAuthorizationExtractor<
        Authorization,
        macro_authorization_inbound::AnyPrincipal,
    >,
    State(state): State<DatabasesRouterState<Service, EntityAccess, Authorization>>,
    Json(request): Json<UpdateSharePermissionRequestV2>,
) -> Result<Json<SharePermissionV2>, axum::response::Response>
where
    Service: DatabasesService + DatabaseSharingService,
    EntityAccess: EntityAccessService,
    Authorization: MacroAuthorizationService,
{
    // A public link outlasts an account manager's access and reaches anybody.
    if request.opens_public_link() {
        macro_authorization_inbound::refuse_account_manager_principal(&principal.authorization)
            .map_err(axum::response::IntoResponse::into_response)?;
    }
    state
        .service
        .update_share_permissions(access.entity_access_receipt, request)
        .await
        .map(Json)
        .map_err(|error| axum::response::IntoResponse::into_response(DatabaseApiError::from(error)))
}
