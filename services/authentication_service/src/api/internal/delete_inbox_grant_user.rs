use axum::{
    Json,
    extract::{self, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use shared_types::response::{EmptyResponse, ErrorResponse};
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use crate::api::context::{ApiContext, AuthorizationService};
use crate::rpc::account_links::{DeleteInboxGrantUserError, delete_inbox_grant_user};

#[derive(serde::Deserialize, Debug)]
pub struct DeleteInboxGrantUserQueryParams {
    /// The dedicated FusionAuth user minted for a shared mailbox.
    pub fusionauth_user_id: String,
}

/// Hard-deletes the dedicated FusionAuth user of a torn down shared mailbox; see
/// [`crate::rpc::account_links::delete_inbox_grant_user`].
#[tracing::instrument(skip(ctx, _internal_authorization))]
pub async fn handler(
    State(ctx): State<ApiContext>,
    _internal_authorization: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    extract::Query(DeleteInboxGrantUserQueryParams { fusionauth_user_id }): extract::Query<
        DeleteInboxGrantUserQueryParams,
    >,
) -> Result<Response, Response> {
    delete_inbox_grant_user(&ctx.auth_client, &fusionauth_user_id)
        .await
        .map_err(|error| {
            let status = match &error {
                DeleteInboxGrantUserError::Active => StatusCode::CONFLICT,
                DeleteInboxGrantUserError::Failed(_) => StatusCode::INTERNAL_SERVER_ERROR,
            };
            (
                status,
                Json(ErrorResponse {
                    message: error.to_string().into(),
                }),
            )
                .into_response()
        })?;
    Ok((StatusCode::OK, Json(EmptyResponse::default())).into_response())
}
