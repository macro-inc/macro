//! Handler for `GET /documents/{document_id}/github_prs`.

use super::DocumentRejection;
use axum::{
    Extension, Json,
    extract::{Path, State},
};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::ViewAccessLevel;
use shared_types::document::DocumentBasic;

use super::{DocumentRouterState, Params};
use documents_core::models::{DocumentError, GithubPullRequestsResponse};
use documents_core::ports::DocumentService;

/// Handler for `GET /documents/{document_id}/github_prs`.
///
/// Returns GitHub pull requests associated with a task document.
/// Returns 400 if the document is not a task.
#[utoipa::path(
    tag = "document",
    get,
    path = "/documents/{document_id}/github_prs",
    operation_id = "get_document_github_pull_requests",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    responses(
        (status = 200, body = GithubPullRequestsResponse),
        (status = 400, body = model_error_response::ErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 404, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, access, document_context), err)]
pub async fn get_github_pull_requests_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    Extension(document_context): Extension<DocumentBasic>,
    Path(Params { document_id }): Path<Params>,
) -> Result<Json<GithubPullRequestsResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let response = state
            .service
            .get_task_github_pull_requests(access.entity_access_receipt, &document_context)
            .await?;

        Ok(Json(response))
    }
    .await;
    result.map_err(DocumentRejection)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use utoipa::OpenApi;

    #[derive(OpenApi)]
    #[openapi(
        paths(super::get_github_pull_requests_handler),
        components(schemas(
            documents_core::models::GithubPullRequest,
            documents_core::models::GithubPullRequestCheckRun,
            documents_core::models::GithubPullRequestComment,
            documents_core::models::GithubPullRequestsResponse,
        ))
    )]
    struct ApiDoc;

    #[test]
    fn get_github_pull_requests_openapi_documents_expected_responses() {
        let openapi = serde_json::to_value(ApiDoc::openapi()).expect("OpenAPI should serialize");
        let responses = openapi
            .pointer("/paths/~1documents~1{document_id}~1github_prs/get/responses")
            .and_then(Value::as_object)
            .expect("GitHub PR endpoint should be documented");

        for status in ["200", "400", "401", "404", "500"] {
            assert!(
                responses.contains_key(status),
                "expected {status} response to be documented"
            );
        }

        let pull_request_properties = openapi
            .pointer("/components/schemas/GithubPullRequest/properties")
            .and_then(Value::as_object)
            .expect("GithubPullRequest schema should document properties");
        assert!(
            pull_request_properties.contains_key("foreignEntityId"),
            "GithubPullRequest schema should document foreignEntityId"
        );
    }
}
