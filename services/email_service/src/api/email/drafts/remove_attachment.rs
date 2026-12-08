use super::attachment_error::AttachmentApiError;
use crate::api::context::{ApiContext, AuthorizationService, EmailSvc};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use axum_extra::extract::Cached;
use email_inbound::axum::api_types::DraftEditPrecondition;
use email_inbound::axum::axum_impls::EmailLinkExtractor;
use shared_types::response::EmptyResponse;
use shared_types::response::ErrorResponse;
use utoipa::IntoParams;
use uuid::Uuid;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};
#[derive(serde::Serialize, serde::Deserialize, Debug, IntoParams)]
pub struct PathParams {
    /// The ID of the draft to remove the attachment from.
    pub id: Uuid,
    /// The ID of the attachment to remove.
    pub attachment_id: Uuid,
}

/// Remove an attachment from a draft.
#[utoipa::path(
    delete,
    tag = "Drafts",
    path = "/email/drafts/{id}/attachments/{attachment_id}",
    operation_id = "remove_draft_attachment",
    params(PathParams, DraftEditPrecondition),
    responses(
        (status = 201, body = EmptyResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, err)]
pub async fn handler(
    Query(precondition): Query<DraftEditPrecondition>,
    State(ctx): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Cached(EmailLinkExtractor(link, _)): Cached<EmailLinkExtractor<EmailSvc, AuthorizationService>>,
    Path(PathParams {
        id: draft_id,
        attachment_id,
    }): Path<PathParams>,
) -> Result<impl IntoResponse, AttachmentApiError> {
    let actor = &authorization.authorization.user.macro_user_id;
    ctx.draft_attachments
        .remove(
            actor,
            link.id,
            draft_id,
            attachment_id,
            email_core::draft_attachments::RemovalKind::UploadedOrNative,
            precondition.draft_generation,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
