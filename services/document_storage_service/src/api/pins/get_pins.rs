use crate::model::response::pin::GetPinsResponse;
use crate::{
    api::context::{ApiContext, AuthorizationService},
    model::response::pin::UserPinsResponse,
};
use axum::extract::State;
use axum::{http::StatusCode, response::IntoResponse};
use shared_types::response::{GenericErrorResponse, GenericResponse};
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

/// Gets the users pinned items
#[utoipa::path(
        get,
        path = "/pins",
        responses(
            (status = 200, body=GetPinsResponse),
            (status = 401, body=GenericErrorResponse),
            (status = 500, body=GenericErrorResponse),
        )
    )]
#[tracing::instrument(skip(ctx, user), fields(user_id=?user.authorization.user.macro_user_id))]
pub async fn get_pins_handler(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
) -> impl IntoResponse {
    let pins = match macro_db_client::pins::get_pins(
        ctx.db.clone(),
        user.authorization.user.macro_user_id.as_ref(),
    )
    .await
    {
        Ok(pins) => pins,
        Err(err) => {
            tracing::error!(error=?err, user_id=?user.authorization.user.macro_user_id, "failed to get users pinned items");
            return GenericResponse::builder()
                .message("failed to get pins")
                .is_error(true)
                .send(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    let response_data = UserPinsResponse { recent: pins };

    GenericResponse::builder()
        .data(&response_data)
        .send(StatusCode::OK)
}
