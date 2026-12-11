use crate::error_handler::error_handler;
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use serde::Deserialize;
use shared_types::document::DocumentBasic;
use sqlx::{PgPool, Pool, Postgres};

#[derive(Deserialize)]
pub struct Params {
    pub document_id: String,
}

/// Finds the requested document and returns the basic document information to be used in the
/// request context
#[tracing::instrument(skip(db))]
pub(in crate::cloud_storage::document) async fn get_basic_document(
    db: &Pool<Postgres>,
    document_id: &str,
) -> Result<DocumentBasic, (StatusCode, String)> {
    let result: DocumentBasic = macro_db_client::document::get_basic_document(db, document_id)
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "failed to get document");
            if e.to_string()
                .contains("no rows returned by a query that expected to return at least one row")
            {
                return (
                    StatusCode::NOT_FOUND,
                    format!("document with id \"{}\" was not found", document_id),
                );
            }
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "unknown error occurred".to_string(),
            )
        })?;

    Ok(result)
}

/// Finds the requested document: `Ok(None)` when no document has this id, or
/// the error response for a failed lookup. For a middleware that decides
/// itself how to answer a missing document (see [`not_found_response`]).
pub async fn find_basic_document(
    db: &Pool<Postgres>,
    document_id: &str,
) -> Result<Option<DocumentBasic>, Response> {
    match get_basic_document(db, document_id).await {
        Ok(document) => Ok(Some(document)),
        Err((StatusCode::NOT_FOUND, _)) => Ok(None),
        Err((status_code, msg)) => Err(error_handler(&msg, status_code)),
    }
}

/// The 404 [`handler`] answers for a document id with no document.
pub fn not_found_response(document_id: &str) -> Response {
    error_handler(
        &format!("document with id \"{}\" was not found", document_id),
        StatusCode::NOT_FOUND,
    )
}

/// Validates the document exists and inserts DocumentBasic into req context.
///
/// It answers 404 for a missing document to any caller, before the handler
/// authenticates, so only routes reachable by internal callers alone may use
/// it.
pub async fn handler(
    State(db): State<PgPool>,
    Path(Params { document_id }): Path<Params>,
    mut req: Request,
    next: Next,
) -> Result<Response, Response> {
    let document = get_basic_document(&db, &document_id)
        .await
        .map_err(|(status_code, msg)| error_handler(&msg, status_code))?;

    req.extensions_mut().insert(document);
    Ok(next.run(req).await)
}
