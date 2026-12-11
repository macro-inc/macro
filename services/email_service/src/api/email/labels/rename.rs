use crate::api::context::{ApiContext, AuthorizationService};
use axum::{
    Extension, Json,
    extract::{Path, State},
    response::Response,
};
use email_types::service::link::Link;
use macro_authorization_inbound::{MacroAuthorizationExtractor, UserOrInternal};
use shared_types::response::ErrorResponse;
use tracing::Instrument;
use utoipa::ToSchema;
use uuid::Uuid;

/// A new display name for an existing provider label.
#[derive(Debug, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct RenameLabelRequest {
    pub label_name: String,
}

/// Provider acceptance and whether catalog reconciliation has caught up.
#[derive(Debug, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct RenameLabelResponse {
    pub synchronized: bool,
}

#[utoipa::path(
    patch,
    tag = "Labels",
    path = "/email/labels/{id}",
    operation_id = "rename_label",
    params(("id" = Uuid, Path, description = "Local label ID.")),
    request_body = RenameLabelRequest,
    responses(
        (status = 200, body = RenameLabelResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 429, body = ErrorResponse),
        (status = 500, body = ErrorResponse)
    )
)]
#[tracing::instrument(skip_all, fields(%label_id))]
pub(crate) async fn handler(
    State(ctx): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Extension(link): Extension<Link>,
    Path(label_id): Path<Uuid>,
    Json(request): Json<RenameLabelRequest>,
) -> Result<Json<RenameLabelResponse>, Response> {
    let actor = authorization.authorization.user.macro_user_id;
    if !ctx.label_management.enabled(&actor).await {
        return Err(super::settings_error(
            email_core::mailbox::MailboxError::InvalidInput("renaming labels is not available yet"),
        ));
    }
    let service = ctx.label_rename;
    // Once accepted, disconnecting the browser must not cancel publication.
    let result = tokio::spawn(
        async move {
            service
                .rename(&actor, link.id, label_id, &request.label_name)
                .await
        }
        .instrument(tracing::Span::current()),
    )
    .await
    .map_err(|_| super::settings_error(email_core::mailbox::MailboxError::Persistence))?;
    let synchronized = result.map_err(super::settings_error)?;
    Ok(Json(RenameLabelResponse { synchronized }))
}
