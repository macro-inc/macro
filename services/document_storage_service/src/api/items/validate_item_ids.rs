use crate::api::MACRO_INTERNAL_USER_ID;
use crate::api::context::{ApiContext, AuthorizationService};
use axum::extract::{Json, State};
use axum::http::StatusCode;
use shared_types::document_storage_service_internal::{
    ValidateItemIDsRequest, ValidateItemIDsResponse,
};
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

/// Validates the user has access to the provided list of item ids
#[tracing::instrument(skip(ctx, user), fields(user_id=?user.authorization.user.macro_user_id))]
pub async fn handler(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Json(req): Json<ValidateItemIDsRequest>,
) -> Result<(StatusCode, Json<ValidateItemIDsResponse>), (StatusCode, String)> {
    tracing::info!("validate_item_ids");

    let user_id = user.authorization.user.user_context.user_id.clone();

    if matches!(user_id.as_str(), "" | MACRO_INTERNAL_USER_ID) {
        return Err((
            StatusCode::UNAUTHORIZED,
            "No user id found in context".to_string(),
        ));
    }

    let items = match macro_db_client::item_access::validate_user_accessible_items(
        &ctx.db, &user_id, req.items,
    )
    .await
    {
        Ok(items) => items,
        Err(e) => {
            tracing::error!(error=?e, "unable to get item ids");
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "unable to get item ids".to_string(),
            ));
        }
    };

    Ok((StatusCode::OK, Json(ValidateItemIDsResponse { items })))
}
