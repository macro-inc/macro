use crate::api::context::{ApiContext, AuthorizationService};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use email_core::mailbox::label_catalog_look::LabelCatalogLookError;
use shared_types::response::{EmptyResponse, ErrorResponse};
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct RefreshLabelsError(#[from] LabelCatalogLookError);

impl IntoResponse for RefreshLabelsError {
    fn into_response(self) -> Response {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                message: "internal error".into(),
            }),
        )
            .into_response()
    }
}

/// Reads Gmail's label list again for each Gmail inbox the caller owns or is
/// a delegate of, at most once per inbox per five minutes. Gmail reports
/// neither a new label nor a rename, so without new mail they reach Macro only
/// when someone looks at labels. The reads are queued and the response returns
/// at once; changed labels arrive the way other label changes do.
#[utoipa::path(
    post,
    tag = "Labels",
    path = "/email/labels/refresh",
    operation_id = "refresh_labels",
    responses(
            (status = 202, body=EmptyResponse),
            (status = 401, body=ErrorResponse),
            (status = 500, body=ErrorResponse),
    )
)]
#[tracing::instrument(skip(ctx, authorization), fields(fusionauth_user_id=authorization.authorization.user.user_context.fusion_user_id), err)]
pub(crate) async fn handler(
    State(ctx): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
) -> Result<Response, RefreshLabelsError> {
    ctx.label_catalog_look
        .look(&authorization.authorization.user.macro_user_id)
        .await?;
    Ok(StatusCode::ACCEPTED.into_response())
}
