//! A Word document's live paragraphs for the search indexer: DSS owns room
//! reads and the `docx-live-export` flag, so search reads them here.

use crate::api::context::{ApiContext, AuthorizationService};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use documents_core::word_blocks::LiveWordBlocks;
use macro_authorization_inbound::{InternalOnly, MacroAuthorizationExtractor};
use shared_types::response::ErrorResponse;

#[derive(serde::Deserialize)]
pub struct Params {
    pub document_id: String,
}

/// The live paragraphs of a Word document, 404 when its upload is the
/// document (not a Word document, the flag is off for its owner, or nobody
/// has opened it): then search indexes the upload's PDF. The domain's
/// `docx.live_blocks` span records the read.
pub(crate) async fn handler(
    _auth: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    State(ctx): State<ApiContext>,
    Path(Params { document_id }): Path<Params>,
) -> Response {
    match ctx
        .documents_state
        .service
        .live_word_blocks(&document_id)
        .await
    {
        Ok(Some(blocks)) => (StatusCode::OK, Json::<LiveWordBlocks>(blocks)).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                message: "the document has no live Word copy to read".into(),
            }),
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                message: "unable to read the live Word document".into(),
            }),
        )
            .into_response(),
    }
}
