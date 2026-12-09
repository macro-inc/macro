//! Handler for `GET /code`.

use axum::{Json, extract::State};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use super::{ReferralApiError, ReferralRouterState};
use referral_core::models::ReferralCode;
use referral_core::ports::ReferralService;

/// Handler for `GET /referral-code`.
///
/// Returns the authenticated user's referral code.
#[utoipa::path(
    tag = "referral",
    get,
    path = "/referral/code",
    operation_id = "get_referral_code",
    responses(
        (status = 200, body = String),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, authorization), err)]
pub async fn get_referral_code_handler<T: ReferralService, R, Auth: MacroAuthorizationService>(
    State(state): State<ReferralRouterState<T, R, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<ReferralCode>, ReferralApiError> {
    let user = authorization.authorization.user;
    let code = state
        .service
        .get_referral_code_for_user(&user.macro_user_id)
        .await?;

    Ok(Json(code))
}
