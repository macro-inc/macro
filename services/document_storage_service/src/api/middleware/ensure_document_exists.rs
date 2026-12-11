//! Loads the path's document for public document routes.
//!
//! A route's handler authorizes after its middleware runs, so a middleware
//! that answered 404 for a missing document would tell anyone, signed in or
//! not, which ids exist. This one answers a missing document as an existing
//! one the caller can't open: the credential is checked first, and only
//! internal callers learn the id doesn't exist.

use axum::{
    extract::{Path, Request, State},
    middleware::Next,
    response::{IntoResponse, Response},
};
use entity_access_inbound::axum_extractors::{MissingDocument, missing_document};
use macro_middleware::cloud_storage::document::ensure_document_exists::{
    Params, find_basic_document, not_found_response,
};

use crate::api::context::{ApiContext, AuthorizationService, EntityAccessService};

/// Inserts the path's [`DocumentBasic`](shared_types::document::DocumentBasic)
/// into the request, or answers a missing document as above.
pub(crate) async fn handler(
    State(ctx): State<ApiContext>,
    Path(Params { document_id }): Path<Params>,
    mut req: Request,
    next: Next,
) -> Response {
    match find_basic_document(&ctx.db, &document_id).await {
        Ok(Some(document)) => {
            req.extensions_mut().insert(document);
            next.run(req).await
        }
        Ok(None) => {
            let (mut parts, _) = req.into_parts();
            match missing_document::<ApiContext, EntityAccessService, AuthorizationService>(
                &mut parts,
                &ctx,
                &document_id,
            )
            .await
            {
                MissingDocument::RevealToInternal => not_found_response(&document_id),
                MissingDocument::Reject(rejection) => rejection.into_response(),
            }
        }
        Err(response) => response,
    }
}
