use axum::http::StatusCode;
use sqlx::{Pool, Postgres};
use tracing::instrument;

use crate::model::request::documents::save::SaveDocumentRequest;
use shared_types::document::response::DocumentResponseMetadata;
use shared_types::document::{DocumentBasic, DocumentMetadata, FileType};

/// Saves a document to the database and updates all other necessary items with the new document.
/// In the event of an error, returns status code, error message and optional document id/document
/// version id pair.
/// **note** If document id is present we need to handle cleanup
#[instrument(
    skip(db, document_context, save_document_request),
    fields(document_name=%document_context.document_name,owner=%document_context.owner,file_type=%file_type)
)]
#[expect(clippy::type_complexity, reason = "too annoying to fix now")]
pub async fn save_document(
    db: &Pool<Postgres>,
    document_id: &str,
    file_type: FileType,
    document_context: &DocumentBasic,
    save_document_request: SaveDocumentRequest,
) -> Result<DocumentResponseMetadata, (StatusCode, String, Option<(String, i64)>)> {
    tracing::trace!("saving document");

    let document_metadata: DocumentMetadata = match macro_db_client::document::save_document(
        db,
        document_id,
        file_type,
        save_document_request.sha.as_deref(),
        save_document_request.modification_data,
        save_document_request.new_bom.clone(),
    )
    .await
    {
        Ok(document_metadata) => document_metadata,
        Err(e) => {
            tracing::error!(error=?e, "unable to save document");
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "unable to save document".to_string(),
                None,
            ));
        }
    };

    let document_response_metadata = match DocumentResponseMetadata::from_document_metadata(
        &document_metadata,
    ) {
        Ok(document_response_metadata) => document_response_metadata,
        Err(e) => {
            tracing::error!(error=?e, "unable to convert document metadata. this should never happen");
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "unable to convert document metadata".to_string(),
                Some((
                    document_metadata.document_id,
                    document_metadata.document_version_id,
                )),
            ));
        }
    };

    Ok(document_response_metadata)
}
