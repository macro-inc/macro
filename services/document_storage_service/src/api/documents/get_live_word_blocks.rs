//! A Word document's live paragraphs for the search indexer, read via `office_runtime`.

use crate::api::context::{ApiContext, AuthorizationService};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use documents_core::word_blocks::{LiveWordBlock, LiveWordBlocks};
use entity_access_core::models::{EntityAccessReceipt, EntityType, ViewAccessLevel};
use macro_authorization_inbound::{InternalOnly, MacroAuthorizationExtractor};
use office_runtime_core::{OfficeProjection, OfficeRuntimeError, OfficeSyncRoomPort};
use shared_types::response::ErrorResponse;

#[derive(serde::Deserialize)]
pub struct Params {
    pub document_id: String,
}

/// The live paragraphs of a Word document, 404 when its upload is the
/// document (not a Word document or nobody has opened it yet): then search
/// indexes the upload's PDF.
#[tracing::instrument(name = "docx.live_blocks", skip_all, fields(document_id = %document_id))]
pub(crate) async fn handler(
    _auth: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    State(ctx): State<ApiContext>,
    Path(Params { document_id }): Path<Params>,
) -> Response {
    match ctx.office_runtime.sync().room_exists(&document_id).await {
        Ok(false) => return not_found(),
        Ok(true) => {}
        Err(error) => {
            tracing::error!(error = ?error, "unable to check for the document's live Word room");
            return internal_error();
        }
    }

    let receipt = EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_internal_user(
        &document_id,
        EntityType::Document,
    );
    match ctx.office_runtime.project_office_document(&receipt).await {
        Ok(projected) => match projected.projection {
            OfficeProjection::Word(word) => {
                let blocks = word
                    .blocks
                    .into_iter()
                    .map(|block| LiveWordBlock {
                        id: block.block_id.as_str().to_owned(),
                        text: block.block.plain_text(),
                    })
                    .collect();
                (StatusCode::OK, Json(LiveWordBlocks { blocks })).into_response()
            }
            _ => not_found(),
        },
        Err(OfficeRuntimeError::NotFound | OfficeRuntimeError::UnsupportedFileType) => not_found(),
        Err(error) => {
            tracing::error!(error = ?error, "unable to project live Word document");
            internal_error()
        }
    }
}

fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(ErrorResponse {
            message: "the document has no live Word copy to read".into(),
        }),
    )
        .into_response()
}

fn internal_error() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(ErrorResponse {
            message: "unable to read the live Word document".into(),
        }),
    )
        .into_response()
}
