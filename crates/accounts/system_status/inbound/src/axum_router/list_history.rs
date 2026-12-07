//! Handler for `GET /system-status/history`.

use axum::{Json, extract::State};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use super::{SystemStatusHistory, SystemStatusRouterState};
use crate::axum_router::SystemStatusApiError;
use system_status_core::ports::SystemStatusService;

/// Recent status updates, newest first, with who set each. Macro staff only.
#[utoipa::path(
    tag = "system_status",
    get,
    path = "/system-status/history",
    operation_id = "list_system_status_history",
    responses(
        (status = 200, body = SystemStatusHistory),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 403, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, err)]
pub async fn handler<T: SystemStatusService, Auth: MacroAuthorizationService>(
    State(state): State<SystemStatusRouterState<T, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<SystemStatusHistory>, SystemStatusApiError> {
    let caller = &authorization.authorization.user.macro_user_id;
    let updates = state.service.history(caller).await?;
    Ok(Json(SystemStatusHistory { updates }))
}
