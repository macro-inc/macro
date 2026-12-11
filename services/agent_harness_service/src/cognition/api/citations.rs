#[cfg(test)]
mod test;

use crate::cognition::api::context::{ApiContext, DcsAuthorizationService, DcsEntityAccessService};
use axum::{
    Router,
    extract::{FromRequestParts, Path, Request, State},
    http::StatusCode,
    response::{IntoResponse, Json, Response},
    routing::get,
};
use entity_access_inbound::axum_extractors::{DocumentAccessExtractor, ExtractorError};
use macro_authorization_inbound::{AnyPrincipal, OptionalMacroAuthorizationExtractor};
use macro_db_client::{dcs::get_part_by_id::get_part_by_id, document::get_basic_document};
use permissions_types::share_permission::access_level::ViewAccessLevel;
use shared_types::citations::DocumentTextPart;

/// What a caller who may not view the cited document gets: the same answer as
/// for a citation that does not exist, so the endpoint does not say which ids
/// are real.
const NOT_FOUND: &str = "not found - possible hallucination";

pub fn router() -> Router<ApiContext> {
    Router::new().route("/{id}", get(get_citation_handler))
}

#[derive(serde::Deserialize)]
pub struct Params {
    pub id: String,
}

type ViewDocumentAccess =
    DocumentAccessExtractor<ViewAccessLevel, DcsEntityAccessService, DcsAuthorizationService>;

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, NOT_FOUND).into_response()
}

fn internal_error() -> Response {
    (StatusCode::INTERNAL_SERVER_ERROR, "unable to get citation").into_response()
}

// A citation is a pointer into a document, so the caller gets it exactly
// when they may view that document: by a grant, by link sharing (anonymous
// callers only this way), and only as its owner once it is deleted.
#[utoipa::path(
  get,
  path = "/citations/{id}",
  params(
    ("id" = String, Path, description = "id of the citation")
  ),
  responses(
      (status = 200, body = DocumentTextPart),
      (status = 404, body = String),
      (status = 500, body = String),
  )
)]
#[tracing::instrument(
    skip_all,
    fields(citation_id = %id, document_id = tracing::field::Empty, access = tracing::field::Empty)
)]
pub(crate) async fn get_citation_handler(
    State(ctx): State<ApiContext>,
    Path(Params { id }): Path<Params>,
    // Rejects a bad credential before the lookup, so its answer does not
    // depend on whether the id exists.
    _caller: OptionalMacroAuthorizationExtractor<DcsAuthorizationService, AnyPrincipal>,
    request: Request,
) -> Result<Json<DocumentTextPart>, Response> {
    let span = tracing::Span::current();
    let part = get_part_by_id(ctx.db.clone(), &id)
        .await
        .inspect_err(|error| tracing::error!(error = ?error, "failed to get citation"))
        .map_err(|_| internal_error())?
        .ok_or_else(not_found)?;
    span.record("document_id", part.document_id.as_str());

    let document = get_basic_document(&ctx.db, &part.document_id)
        .await
        .map_err(|error| match error {
            // The part's row cascades with its document, so only a delete
            // racing this read gets here.
            sqlx::Error::RowNotFound => not_found(),
            error => {
                tracing::error!(error = ?error, "failed to get cited document");
                internal_error()
            }
        })?;

    let (mut parts, _body) = request.into_parts();
    parts.extensions.insert(document);
    let (access, result) = match ViewDocumentAccess::from_request_parts(&mut parts, &ctx).await {
        Ok(_) => ("granted", Ok(Json(part))),
        // No view access, a deleted document, or no document at all.
        Err(
            ExtractorError::Unauthorized
            | ExtractorError::UnauthorizedWithMessage(_)
            | ExtractorError::NotFound(_)
            | ExtractorError::BadRequest(_),
        ) => ("refused", Err(not_found())),
        // `_caller` already accepted the credential, so this is not expected.
        Err(error @ ExtractorError::Authorization { .. }) => {
            ("unauthenticated", Err(error.into_response()))
        }
        Err(error @ (ExtractorError::Internal | ExtractorError::Database)) => {
            ("failed", Err(error.into_response()))
        }
    };
    span.record("access", access);
    result
}
