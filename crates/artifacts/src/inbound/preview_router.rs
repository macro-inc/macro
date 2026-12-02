//! `/artifacts/{document_id}/preview`: the stored picture of an artifact's
//! page, for its card on the Artifacts page.
//!
//! The picture shows the page with its own database and shared reads, so it
//! goes only to someone who gets the artifact's own view: a person here only
//! by its public link is a visitor, who sees neither through the page.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRef, Path, Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use chrono::Utc;
use entity_access::domain::ports::EntityAccessService;
use entity_access::inbound::axum_extractors::DocumentAccessExtractor;
use macro_authorization::{MacroAuthorizationService, MacroAuthorizationState};
use model_error_response::ErrorResponse;
use models_permissions::share_permission::access_level::ViewAccessLevel;
use utoipa::OpenApi;

use crate::domain::error::ArtifactError;
use crate::domain::models::Audience;
use crate::domain::preview::api::PreviewsApi;
use crate::inbound::axum_router::ArtifactDocumentContext;
use crate::inbound::shared_reads_router::ViewerAudience;

/// How long a browser keeps a preview before asking again. A new version's
/// picture takes about as long to render.
const PREVIEW_MAX_AGE_SECONDS: u32 = 300;

/// State for the preview route.
pub struct PreviewRouterState<T, D, Svc, Auth> {
    /// The use cases.
    pub service: Arc<T>,
    /// Loads the document a route names.
    pub documents: Arc<D>,
    /// Entity access, for receipts.
    pub access_service: Arc<Svc>,
    /// Request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
    /// Tells a caller with the artifact's own view from a visitor.
    pub audience: Arc<dyn ViewerAudience>,
}

impl<T, D, Svc, Auth> Clone for PreviewRouterState<T, D, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            documents: Arc::clone(&self.documents),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
            audience: Arc::clone(&self.audience),
        }
    }
}

impl<T, D, Svc, Auth> FromRef<PreviewRouterState<T, D, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &PreviewRouterState<T, D, Svc, Auth>) -> Self {
        Arc::clone(&state.access_service)
    }
}

impl<T, D, Svc, Auth> FromRef<PreviewRouterState<T, D, Svc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &PreviewRouterState<T, D, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

async fn load_artifact_document<T, D, Svc, Auth>(
    State(state): State<PreviewRouterState<T, D, Svc, Auth>>,
    Path(params): Path<BTreeMap<String, String>>,
    mut request: Request,
    next: Next,
) -> Response
where
    D: ArtifactDocumentContext,
    T: Send + Sync + 'static,
    Svc: Send + Sync + 'static,
    Auth: Send + Sync + 'static,
{
    let Some(document_id) = params.get("document_id") else {
        return ArtifactError::NotFound.into_response();
    };
    match state.documents.load(document_id).await {
        Ok(Some(document)) if document.file_type.as_deref() == Some("artifact") => {
            request.extensions_mut().insert(document);
            next.run(request).await
        }
        Ok(_) => ArtifactError::NotFound.into_response(),
        Err(error) => error.into_response(),
    }
}

/// The picture of the artifact's page, for someone who gets its own view.
/// 404 until a render has stored one; asks for a new render when the last
/// is a day old.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/preview",
    operation_id = "get_artifact_preview",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 200, description = "The picture, a WebP image", content_type = "image/webp", body = Vec<u8>),
        (status = 401, body = ErrorResponse),
        (status = 403, description = "Only the artifact's link lets the caller in", body = ErrorResponse),
        (status = 404, description = "No preview yet", body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn get_preview_handler<T, D, Svc, Auth>(
    State(state): State<PreviewRouterState<T, D, Svc, Auth>>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Response, ArtifactError>
where
    T: PreviewsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let receipt = &access.entity_access_receipt;
    if state.audience.audience(receipt).await? == Audience::Visitor {
        return Err(ArtifactError::LinkOnly);
    }
    let image = state
        .service
        .preview(&receipt.entity().entity_id, Utc::now())
        .await?;
    let etag = HeaderValue::from_str(&format!("\"v{}\"", image.version))
        .map_err(|error| ArtifactError::Internal(error.into()))?;
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("image/webp")),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_str(&format!("private, max-age={PREVIEW_MAX_AGE_SECONDS}"))
                    .map_err(|error| ArtifactError::Internal(error.into()))?,
            ),
            (header::ETAG, etag),
        ],
        image.bytes,
    )
        .into_response())
}

/// The OpenAPI description of the preview route.
#[derive(OpenApi)]
#[openapi(paths(get_preview_handler))]
pub struct PreviewApiDoc;

/// The preview route, to nest at `/artifacts` beside
/// [`crate::inbound::axum_router::artifacts_router`].
pub fn preview_router<T, D, Svc, Auth, S>(state: PreviewRouterState<T, D, Svc, Auth>) -> Router<S>
where
    T: PreviewsApi,
    D: ArtifactDocumentContext,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/{document_id}/preview",
            get(get_preview_handler::<T, D, Svc, Auth>),
        )
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            load_artifact_document::<T, D, Svc, Auth>,
        ))
        .with_state(state)
}
