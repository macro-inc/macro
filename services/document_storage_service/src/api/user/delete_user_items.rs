use crate::api::context::{ApiContext, AuthorizationService};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use shared_types::response::{EmptyResponse, GenericErrorResponse};
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

#[derive(serde::Deserialize)]
pub struct Params {
    pub user_id: String,
}

/// deletes the users items
#[utoipa::path(
        delete,
        path = "/users/{user_id}/items",
        operation_id = "delete_user_items",
        params(
            ("user_id" = String, Path, description = "ID of the user")
        ),
        responses(
            (status = 200, body=EmptyResponse),
            (status = 401, body=GenericErrorResponse),
            (status = 500, body=GenericErrorResponse),
        )
    )]
pub async fn delete_user_items_handler(
    State(ctx): State<ApiContext>,
    _auth: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    Path(Params { user_id }): Path<Params>,
) -> Result<Response, Response> {
    crate::service::delete_user_items::delete_user_items(&ctx.db, &ctx.sqs_client, &user_id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())?;
    Ok(StatusCode::OK.into_response())
}
