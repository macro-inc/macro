//! Owner-visible sharing policy for live, archived, and imported calls.

use super::*;
use entity_access_core::models::OwnerAccessLevel;
use permissions_types::share_permission::SharePermissionV2;

/// Read all saved channel, link, and team grants for a call's share menu.
#[utoipa::path(
    get,
    operation_id = "get_call_share_permissions",
    path = "/call/record/{call_id}/permissions",
    params(("call_id" = Uuid, Path, description = "Call ID")),
    responses(
        (status = 200, body = SharePermissionV2),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_call_share_permissions_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: CallAccessLevelExtractor<OwnerAccessLevel, Svc, Auth>,
) -> Result<Json<SharePermissionV2>, CallHttpError> {
    state
        .service
        .get_call_share_permissions(access.entity_access_receipt)
        .await
        .map(Json)
        .map_err(CallHttpError::from)
}
