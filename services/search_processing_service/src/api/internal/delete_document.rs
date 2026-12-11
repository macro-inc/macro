use crate::api::context::{ApiContext, AuthorizationService};
use axum::{
    extract::{self, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use opensearch_client::OpensearchClient;
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

#[derive(serde::Deserialize)]
pub struct Params {
    pub document_id: String,
}

/// Deletes a given document from the open search index
#[tracing::instrument(skip(ctx, _internal_authorization))]
pub async fn handler(
    State(ctx): State<ApiContext>,
    _internal_authorization: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    extract::Path(Params { document_id }): extract::Path<Params>,
) -> Response {
    tracing::info!("delete document request initiated");
    delete_from_index(&ctx.opensearch_client, &document_id).await
}

/// Answers 204 once the document's nodes are gone from the index.
async fn delete_from_index(opensearch: &OpensearchClient, document_id: &str) -> Response {
    match opensearch.delete_document(document_id, None).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            tracing::error!(error=?e, "failed to delete document");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to delete document",
            )
                .into_response()
        }
    }
}

#[cfg(test)]
mod test;
