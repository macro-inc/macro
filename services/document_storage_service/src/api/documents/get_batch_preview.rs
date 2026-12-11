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
use entity_access_core::models::{AccessError, EntityType};
use entity_access_core::ports::EntityAccessService;
use entity_access_core::preview::{
    MAX_PREVIEW_IDS, PreviewCandidate, PreviewViewer, viewable_preview_ids,
};
use entity_access_inbound::preview::preview_viewer;
use model_owner::Owner;
use reqwest::StatusCode;
use shared_types::document::{DocumentPreview, DocumentPreviewV2, WithDocumentId};
use shared_types::response::{GenericErrorResponse, GenericResponse};
use {
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternalService,
};

#[cfg(test)]
mod test;

// A preview describes only a document the caller may read: its owner, a user it
// is shared with, anyone when it is public by link, or an internal service.
// Other documents come back as `no_access`, and a caller with no credential is
// never told which ids exist.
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
        (status = 400, body=GenericErrorResponse, description = "document_ids exceeds MAX_PREVIEW_IDS"),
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

    if let Some(refusal) = refuse_oversized_batch(&req.document_ids) {
        return Err(refusal);
    }

    // Ensure the document ids are unique to prevent duplicate work
    let unique_document_ids: HashSet<String> = req.document_ids.iter().cloned().collect();
    let document_ids: Vec<String> = unique_document_ids.into_iter().collect();

    let viewer = preview_viewer(user.authorization.as_ref());
    let viewer_id = match viewer {
        PreviewViewer::User(user_id) => Some(user_id),
        PreviewViewer::Internal | PreviewViewer::Anonymous => None,
    };

    let document_preview_results =
        macro_db_client::document::preview::batch_get_document_preview_v2(
            &ctx.db,
            &document_ids,
            viewer_id,
        )
        .await
        .map_err(|err| {
            tracing::error!(error=?err, "unable to get document preview");
            preview_failed()
        })?;

    let result = document_previews(
        ctx.entity_access_service.as_ref(),
        viewer,
        document_preview_results,
    )
    .await
    .map_err(|err| {
        tracing::error!(error=?err, "unable to check document preview access");
        preview_failed()
    })?;

    Ok((
        StatusCode::OK,
        Json(GetBatchPreviewResponse { previews: result }),
    ))
}

/// The 400 for a request naming more ids than one batch may, before any lookup.
fn refuse_oversized_batch(document_ids: &[String]) -> Option<Response> {
    (document_ids.len() > MAX_PREVIEW_IDS).then(|| {
        GenericResponse::builder()
            .message(&format!(
                "document_ids exceeds maximum batch size of {MAX_PREVIEW_IDS}"
            ))
            .is_error(true)
            .send(StatusCode::BAD_REQUEST)
            .into_response()
    })
}

fn preview_failed() -> Response {
    GenericResponse::builder()
        .message("failed to retrive document previews")
        .is_error(true)
        .send(StatusCode::INTERNAL_SERVER_ERROR)
        .into_response()
}

/// Each looked-up document's preview, as `viewer` may see it.
async fn document_previews<S: EntityAccessService>(
    access: &S,
    viewer: PreviewViewer<'_>,
    documents: Vec<DocumentPreviewV2>,
) -> Result<Vec<DocumentPreview>, AccessError> {
    let viewable = {
        let candidates: Vec<PreviewCandidate<'_>> = documents
            .iter()
            .filter_map(|document| match document {
                DocumentPreviewV2::Found(data) => Some(PreviewCandidate {
                    entity_id: &data.document_id,
                    owner: Owner::from_principal_str(&data.owner).ok(),
                }),
                DocumentPreviewV2::DoesNotExist(_) => None,
            })
            .collect();
        viewable_preview_ids(access, viewer, EntityType::Document, &candidates).await?
    };
    let sees_missing = viewer.sees_missing_items();

    Ok(documents
        .into_iter()
        .map(|document| match document {
            DocumentPreviewV2::Found(data) if viewable.contains(&data.document_id) => {
                DocumentPreview::Access(data)
            }
            DocumentPreviewV2::Found(data) => DocumentPreview::NoAccess(WithDocumentId {
                document_id: data.document_id,
            }),
            DocumentPreviewV2::DoesNotExist(missing) if sees_missing => {
                DocumentPreview::DoesNotExist(missing)
            }
            DocumentPreviewV2::DoesNotExist(missing) => DocumentPreview::NoAccess(missing),
        })
        .collect())
}
