//! Handler for `POST /documents/github_prs/tasks`.

use crate::axum_router::DocumentRejection;
use axum::{Json, extract::State};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::ActingUser,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use super::DocumentRouterState;
use documents_core::models::{
    DocumentError, GithubPullRequestTasksRequest, GithubPullRequestTasksResponse,
};
use documents_core::ports::DocumentService;

/// Handler for `POST /documents/github_prs/tasks`.
///
/// Returns the task documents each of up to 100 GitHub pull requests references, for the pull
/// requests the caller can see.
#[utoipa::path(
    tag = "document",
    post,
    path = "/documents/github_prs/tasks",
    operation_id = "get_github_pull_request_tasks",
    request_body = GithubPullRequestTasksRequest,
    responses(
        (status = 200, body = GithubPullRequestTasksResponse),
        (status = 400, body = model_error_response::ErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, err)]
pub async fn get_github_pull_request_tasks_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    caller: MacroAuthorizationExtractor<Auth, ActingUser>,
    Json(request): Json<GithubPullRequestTasksRequest>,
) -> Result<Json<GithubPullRequestTasksResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async {
        let user_id = caller.authorization.user.macro_user_id;
        Ok(Json(
            state
                .service
                .get_github_pull_request_tasks(user_id.as_ref(), request.github_keys)
                .await?,
        ))
    }
    .await;
    result.map_err(DocumentRejection)
}
