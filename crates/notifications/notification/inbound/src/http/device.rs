//! HTTP handlers for device registration.

use axum::{
    Json, Router,
    extract::State,
    routing::{delete, post},
};
use model_error_response::ErrorResponse;
use reqwest::StatusCode;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::NotAccountManager, macro_authorization_inbound::UserOrInternal,
};

use crate::http::NotificationRouterState;
use notification_core::models::device::DeviceRequest;
use notification_core::service::NotificationReader;

/// Construct the device registration router.
pub fn device_router<S, Auth>() -> Router<NotificationRouterState<S, Auth>>
where
    S: NotificationReader,
    Auth: MacroAuthorizationService,
{
    Router::new()
        .route("/register", post(register_device::<S, Auth>))
        .route("/unregister", delete(unregister_device::<S, Auth>))
}

/// Register a device for push notifications. An account manager may not: the
/// device would keep receiving the account's pushes and call tokens after the
/// manager's access is revoked.
#[tracing::instrument(skip(state, user, req))]
async fn register_device<S: NotificationReader, Auth: MacroAuthorizationService>(
    State(state): State<NotificationRouterState<S, Auth>>,
    user: MacroAuthorizationExtractor<Auth, NotAccountManager<UserOrInternal>>,
    Json(req): Json<DeviceRequest>,
) -> Result<Json<()>, (StatusCode, Json<ErrorResponse<'static>>)> {
    state
        .inner
        .register_device(
            user.authorization.user.macro_user_id,
            &req.token,
            &req.device_type,
            req.native_call_capable,
        )
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "failed to register device");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "unable to register device".into(),
                }),
            )
        })?;

    Ok(Json(()))
}

/// Unregister the calling user's device from push notifications.
#[tracing::instrument(skip(state, user, req))]
async fn unregister_device<S: NotificationReader, Auth: MacroAuthorizationService>(
    State(state): State<NotificationRouterState<S, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Json(req): Json<DeviceRequest>,
) -> Result<Json<()>, (StatusCode, Json<ErrorResponse<'static>>)> {
    state
        .inner
        .unregister_device(
            user.authorization.user.macro_user_id,
            &req.token,
            &req.device_type,
        )
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "failed to unregister device");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "unable to unregister device".into(),
                }),
            )
        })?;

    Ok(Json(()))
}
