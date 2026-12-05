use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use macro_db_client::user::get_user_name::get_user_name;

use crate::api::context::{ApiContext, AuthorizationService};

use shared_types::response::ErrorResponse;
use shared_types::user::UserName;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

/// Retrieves the name of a particular user.
#[utoipa::path(
        get,
        path = "/user/name",
        operation_id = "get_user_name",
        responses(
            (status = 200, body=UserName),
            (status = 401, body=String),
            (status = 500, body=ErrorResponse),
        ),
    )]
#[tracing::instrument(skip(ctx, authorization))]
pub async fn handler(
    State(ctx): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
) -> Result<Response, Response> {
    let mut user_name = get_user_name(
        &ctx.db,
        &authorization.authorization.user.user_context.fusion_user_id,
    )
        .await
        .map_err(|e| {
            tracing::error!(error=?e, user_id = %authorization.authorization.user.user_context.user_id, "failed to update user name");
            (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
        })?;
    // This name's id is the account's uuid, so the caller's own id says
    // which address to show.
    let caller = authorization
        .authorization
        .user
        .user_context
        .user_id
        .as_str();
    user_name.email = ctx.shown_emails.emails(&[caller]).await.pop().flatten();
    Ok((StatusCode::OK, Json(user_name)).into_response())
}
