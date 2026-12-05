use crate::api::context::{ApiContext, AuthorizationService};
use crate::model::response::history::GetUserHistoryResponse;
use axum::extract::State;
use axum::{Extension, http::StatusCode, response::IntoResponse};
use shared_types::response::{GenericErrorResponse, GenericResponse};
use shared_types::version::ApiVersionEnum;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

/// Gets the users history
#[utoipa::path(
        get,
        path = "/history",
        responses(
            (status = 200, body=GetUserHistoryResponse),
            (status = 401, body=GenericErrorResponse),
            (status = 500, body=GenericErrorResponse),
        )
    )]
#[tracing::instrument(skip(ctx, user), fields(user_id=?user.authorization.user.macro_user_id))]
pub async fn get_history_handler(
    State(ctx): State<ApiContext>,
    api_version: Extension<ApiVersionEnum>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
) -> impl IntoResponse {
    tracing::info!("get_history_handler");

    let history = match macro_db_client::history::get_user_history(
        &ctx.db,
        user.authorization.user.macro_user_id.as_ref(),
    )
    .await
    {
        Ok(history) => history,
        Err(e) => {
            tracing::error!(error=?e, user_id=?user.authorization.user.macro_user_id, "unable to get history");
            return GenericResponse::builder()
                .message("unable to get history")
                .is_error(true)
                .send(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    GenericResponse::builder()
        .data(&history)
        .send(StatusCode::OK)
}
