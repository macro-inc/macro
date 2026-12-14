//! Axum route serving a GitHub pull request's images (its attachments, and the files of its
//! repository its bodies link to), merged beside the pull request routes.
//!
//! The route resolves view access to the caller's foreign entity record before the handler runs,
//! the same check as `GET /foreign_entity/{id}`. The image is read with the caller's own GitHub
//! repository access, so a private repository's image reaches only its viewers. An `<img>` loads
//! it with the session cookie.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use model_error_response::ErrorResponse;
use serde::Deserialize;
use {
    entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::ForeignEntityAccessLevelExtractor,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

use super::axum_router::PullRequestHttpError;

use github_pull_requests_core::{
    models::{GithubPullRequestImage, GithubPullRequestImageError},
    ports::GithubPullRequestImages,
};

#[cfg(test)]
mod test;

/// An attachment never changes under its id, and a linked file is usually pinned to a commit, but
/// a viewer's access can end: keep it in the viewer's own cache for a day, never a shared one.
const IMAGE_CACHE_CONTROL: &str = "private, max-age=86400";
/// The response depends on who asks: another account in the same browser, with another session
/// cookie or token, must not reuse it from the cache without its own access check.
const IMAGE_VARY: &str = "Cookie, Authorization";
/// The image is served from the API origin, so opened on its own it must run nothing.
const IMAGE_CONTENT_SECURITY_POLICY: &str = "default-src 'none'; sandbox";

/// Router state for the pull request image route.
pub struct GithubPullRequestImagesRouterState<S, AccessSvc, Auth> {
    service: Arc<S>,
    access_service: Arc<AccessSvc>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<S, AccessSvc, Auth> Clone for GithubPullRequestImagesRouterState<S, AccessSvc, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            access_service: self.access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S, AccessSvc, Auth> GithubPullRequestImagesRouterState<S, AccessSvc, Auth>
where
    S: GithubPullRequestImages,
    AccessSvc: EntityAccessService,
{
    /// Create router state from shared service references and authorization state.
    pub fn new(
        service: Arc<S>,
        access_service: Arc<AccessSvc>,
        authorization_state: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            service,
            access_service,
            authorization_state,
        }
    }
}

impl<S, AccessSvc, Auth> FromRef<GithubPullRequestImagesRouterState<S, AccessSvc, Auth>>
    for Arc<AccessSvc>
{
    fn from_ref(state: &GithubPullRequestImagesRouterState<S, AccessSvc, Auth>) -> Self {
        state.access_service.clone()
    }
}

impl<S, AccessSvc, Auth> FromRef<GithubPullRequestImagesRouterState<S, AccessSvc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &GithubPullRequestImagesRouterState<S, AccessSvc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Build the pull request image router.
///
/// Routes:
/// - `GET /{id}/image?url=` — the attachment or repository file image `url` names.
pub fn github_pull_request_images_router<S, AccessSvc, Auth, T>(
    state: GithubPullRequestImagesRouterState<S, AccessSvc, Auth>,
) -> Router<T>
where
    S: GithubPullRequestImages,
    AccessSvc: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/{id}/image",
            get(|state, access, query| async move {
                get_github_pull_request_image_handler::<S, AccessSvc, Auth>(state, access, query)
                    .await
                    .map(ImageResponse)
                    .map_err(PullRequestImageHttpError)
            }),
        )
        .with_state(state)
}

/// Query for `GET /github_pull_requests/{id}/image`.
#[derive(Debug, Deserialize)]
pub struct ImageQuery {
    /// The image URL as the pull request's Markdown writes it.
    pub url: String,
}

/// Get an image of the pull request behind a foreign entity record the caller can view: an
/// attachment of one of its bodies, or a file of its repository one of them links to.
#[utoipa::path(
    get,
    tag = "github_pull_requests",
    operation_id = "get_github_pull_request_image",
    path = "/github_pull_requests/{id}/image",
    params(
        ("id" = uuid::Uuid, Path, description = "The caller's foreign entity record for the pull request"),
        ("url" = String, Query, description = "The attachment or repository file URL as the pull request's Markdown writes it")
    ),
    responses(
        (status = 200, description = "The image", content_type = "image/*"),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 415, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse),
        (status = 503, body = ErrorResponse),
    )
)]
// No `err`: a missing image or no repository access is an expected answer, and the
// response logs Macro's own failures.
#[tracing::instrument(skip_all)]
pub async fn get_github_pull_request_image_handler<S, AccessSvc, Auth>(
    State(state): State<GithubPullRequestImagesRouterState<S, AccessSvc, Auth>>,
    access: ForeignEntityAccessLevelExtractor<ViewAccessLevel, AccessSvc, Auth>,
    Query(query): Query<ImageQuery>,
) -> Result<GithubPullRequestImage, GithubPullRequestImageError>
where
    S: GithubPullRequestImages,
    AccessSvc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    state
        .service
        .image(access.entity_access_receipt, &query.url)
        .await
}

struct ImageResponse(GithubPullRequestImage);

impl IntoResponse for ImageResponse {
    fn into_response(self) -> Response {
        let image = self.0;
        (
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static(image.content_type),
                ),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static(IMAGE_CACHE_CONTROL),
                ),
                (header::VARY, HeaderValue::from_static(IMAGE_VARY)),
                (
                    header::X_CONTENT_TYPE_OPTIONS,
                    HeaderValue::from_static("nosniff"),
                ),
                (
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static(IMAGE_CONTENT_SECURITY_POLICY),
                ),
            ],
            image.bytes,
        )
            .into_response()
    }
}

struct PullRequestImageHttpError(GithubPullRequestImageError);

impl IntoResponse for PullRequestImageHttpError {
    fn into_response(self) -> Response {
        let (status_code, message) = match self.0 {
            GithubPullRequestImageError::PullRequest(error) => {
                return PullRequestHttpError(error).into_response();
            }
            GithubPullRequestImageError::Upstream(error) => {
                return <upstream_error::UpstreamError as IntoResponse>::into_response(error);
            }
            // Not installed, no claim and no such image answer alike, so the response says
            // nothing about other people's repositories.
            GithubPullRequestImageError::NotFound | GithubPullRequestImageError::Unavailable => {
                (StatusCode::NOT_FOUND, "pull request image not found")
            }
            GithubPullRequestImageError::Unauthorized => {
                (StatusCode::UNAUTHORIZED, "authentication required")
            }
            GithubPullRequestImageError::Unsupported => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "the attachment is not a supported image",
            ),
            GithubPullRequestImageError::Other(error) => {
                tracing::error!(error = ?error, "internal server error");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal server error")
            }
        };

        (
            status_code,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}
