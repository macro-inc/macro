//! Authenticated HTTP routes; the rules live in [`PrivateLinkService`].

use crate::domain::{
    models::{CreatePrivateLink, PrivateLinkCreated, PrivateLinkError, ResolvedPrivateLink},
    ports::{ItemAccess, PrivateLinkRepository},
    service::PrivateLinkService,
};
use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use macro_authorization::{
    MacroAuthorizationExtractor, MacroAuthorizationService, MacroAuthorizationState, UserOnly,
};
use std::sync::Arc;
use tracing::Level;

/// The service and the signed-in user boundary.
pub struct PrivateLinksRouterState<R, A, Auth> {
    /// Domain service.
    pub service: Arc<PrivateLinkService<R, A>>,
    /// Authenticated user boundary.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<R, A, Auth> Clone for PrivateLinksRouterState<R, A, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<R, A, Auth> FromRef<PrivateLinksRouterState<R, A, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &PrivateLinksRouterState<R, A, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Routes nested beneath `/private-links`.
pub fn router<R, A, Auth, S>(state: PrivateLinksRouterState<R, A, Auth>) -> Router<S>
where
    R: PrivateLinkRepository,
    A: ItemAccess,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    Router::new()
        .route("/", post(create_handler::<R, A, Auth>))
        .route("/{token}", get(resolve_handler::<R, A, Auth>))
        .with_state(state)
}

impl IntoResponse for PrivateLinkError {
    fn into_response(self) -> axum::response::Response {
        let status = match &self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Internal(error) => {
                tracing::error!(error = ?error, "private link failed");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (
            status,
            Json(serde_json::json!({ "message": self.to_string() })),
        )
            .into_response()
    }
}

/// Make a private link to an item the caller can see. The same item and path
/// always get the same token.
#[utoipa::path(post, tag = "private-links", operation_id = "create_private_link",
    path = "/private-links", request_body = CreatePrivateLink,
    responses((status = 200, body = PrivateLinkCreated), (status = 400), (status = 401), (status = 403), (status = 500)))]
#[tracing::instrument(err(level = Level::INFO), skip_all)]
pub async fn create_handler<R, A, Auth>(
    State(state): State<PrivateLinksRouterState<R, A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Json(body): Json<CreatePrivateLink>,
) -> Result<Json<PrivateLinkCreated>, PrivateLinkError>
where
    R: PrivateLinkRepository,
    A: ItemAccess,
    Auth: MacroAuthorizationService,
{
    let token = state
        .service
        .create(user.authorization.macro_user_id, body)
        .await?;

    Ok(Json(PrivateLinkCreated {
        token: token.as_str().to_owned(),
    }))
}

/// Open a private link: the in-app path of its item, for a viewer who can see
/// the item through Macro's own permissions (a public link does not count).
/// An unknown link and a viewer without access both answer 404.
#[utoipa::path(get, tag = "private-links", operation_id = "resolve_private_link",
    path = "/private-links/{token}", params(("token" = String, Path)),
    responses((status = 200, body = ResolvedPrivateLink), (status = 401), (status = 404), (status = 500)))]
#[tracing::instrument(err(level = Level::INFO), skip_all)]
pub async fn resolve_handler<R, A, Auth>(
    State(state): State<PrivateLinksRouterState<R, A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(token): Path<String>,
) -> Result<Json<ResolvedPrivateLink>, PrivateLinkError>
where
    R: PrivateLinkRepository,
    A: ItemAccess,
    Auth: MacroAuthorizationService,
{
    let path = state
        .service
        .resolve(user.authorization.macro_user_id, &token)
        .await?;

    Ok(Json(ResolvedPrivateLink {
        path: path.as_str().to_owned(),
    }))
}
