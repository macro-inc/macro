use std::collections::HashSet;

use crate::api::context::{ApiContext, AuthorizationService};
use crate::model::{
    request::documents::preview::GetBatchPreviewRequest,
    response::documents::preview::GetBatchPreviewResponse,
};
use anyhow::Result;
use axum::extract::Json;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use reqwest::StatusCode;
use shared_types::document::{DocumentPreview, DocumentPreviewV2, WithDocumentId};
use shared_types::response::{GenericErrorResponse, GenericResponse};
use {
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternalService,
    macro_authorization_inbound::UserOrInternalServiceAuthorization,
};

#[tracing::instrument(
    skip(ctx, user, req),
    fields(actor = tracing::field::Empty)
)]
#[utoipa::path(
    tag = "document",
    post,
    path = "/documents/preview",
    responses(
        (status = 200, body=GetBatchPreviewResponse),
        (status = 401, body=GenericErrorResponse),
        (status = 404, body=GenericErrorResponse),
        (status = 500, body=GenericErrorResponse),
    )
)]
pub async fn get_batch_preview_handler(
    State(ctx): State<ApiContext>,
    user: OptionalMacroAuthorizationExtractor<AuthorizationService, UserOrInternalService>,
    Json(req): Json<GetBatchPreviewRequest>,
) -> Result<(StatusCode, Json<GetBatchPreviewResponse>), Response> {
    if let Some(actor) = user.acting_entity() {
        tracing::Span::current().record("actor", tracing::field::display(actor));
    }

    // Ensure the document ids are unique to prevent duplicate work
    let unique_document_ids: HashSet<String> = req.document_ids.iter().cloned().collect();
    let document_ids: Vec<String> = unique_document_ids.into_iter().collect();

    let viewer_id = user
        .authorization
        .as_ref()
        .and_then(UserOrInternalServiceAuthorization::acting_user)
        .map(|user| &user.macro_user_id);

    let document_preview_results =
        macro_db_client::document::preview::batch_get_document_preview_v2(
            &ctx.db,
            &document_ids,
            viewer_id,
        )
        .await
        .map_err(|err| {
            tracing::error!(error=?err, "unable to get document preview");
            GenericResponse::builder()
                .message("failed to retrive document previews")
                .is_error(true)
                .send(StatusCode::INTERNAL_SERVER_ERROR)
                .into_response()
        })?;

    let result: Vec<DocumentPreview> = document_preview_results
        .iter()
        .map(|d| match d {
            DocumentPreviewV2::Found(preview_data) => DocumentPreview::Access(preview_data.clone()),
            DocumentPreviewV2::DoesNotExist(preview_data) => {
                DocumentPreview::DoesNotExist(WithDocumentId {
                    document_id: preview_data.document_id.clone(),
                })
            }
        })
        .collect();

    Ok((
        StatusCode::OK,
        Json(GetBatchPreviewResponse { previews: result }),
    ))
}
