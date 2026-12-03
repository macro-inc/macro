//! The team gallery: `GET /artifacts/gallery` lists the caller's team's
//! listed artifacts, and `/artifacts/{document_id}/gallery` reads and sets
//! whether an artifact is listed.
//!
//! Listing shares the artifact with its owner's team, so it is the recorded
//! owner's decision, a person's in the app: any program is refused, whatever
//! its access.

use std::sync::Arc;

use axum::extract::{FromRef, State};
use axum::middleware;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use entity_access::domain::models::MemberTeamRole;
use entity_access::domain::ports::EntityAccessService;
use entity_access::inbound::axum_extractors::{
    DocumentAccessExtractor, OptionalMacroUserTeamExtractorV2,
};
use macro_authorization::{MacroAuthorizationService, MacroAuthorizationState};
use model_error_response::ErrorResponse;
use models_permissions::share_permission::access_level::OwnerAccessLevel;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::error::ArtifactError;
use crate::domain::gallery::api::GalleryApi;
use crate::domain::gallery::models::GalleryEntry;
use crate::domain::models::VersionNumber;
use crate::inbound::axum_router::{ArtifactDocumentContext, load_artifact_document};
use crate::inbound::shared_reads_router::person_only;

/// State for the gallery routes.
pub struct GalleryRouterState<T, D, Svc, Auth> {
    /// The use cases.
    pub service: Arc<T>,
    /// Loads the document a route names.
    pub documents: Arc<D>,
    /// Entity access, for receipts.
    pub access_service: Arc<Svc>,
    /// Request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<T, D, Svc, Auth> Clone for GalleryRouterState<T, D, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            documents: Arc::clone(&self.documents),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<T, D, Svc, Auth> FromRef<GalleryRouterState<T, D, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &GalleryRouterState<T, D, Svc, Auth>) -> Self {
        Arc::clone(&state.access_service)
    }
}

impl<T, D, Svc, Auth> FromRef<GalleryRouterState<T, D, Svc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &GalleryRouterState<T, D, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Whether an artifact is listed in its team's gallery.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactGalleryListing {
    /// It is listed.
    pub listed: bool,
}

/// One artifact in the team gallery.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactGalleryEntryResponse {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// Its owner's user id.
    pub owner_id: String,
    /// The version it serves.
    pub current_version: VersionNumber,
    /// When that version was saved.
    pub updated_at: DateTime<Utc>,
    /// How many artifacts were remixed from it.
    pub remix_count: u32,
}

impl From<GalleryEntry> for ArtifactGalleryEntryResponse {
    fn from(entry: GalleryEntry) -> Self {
        Self {
            document_id: entry.document_id,
            name: entry.name,
            owner_id: entry.owner_id,
            current_version: entry.current_version,
            updated_at: entry.updated_at,
            remix_count: entry.remix_count,
        }
    }
}

/// `GET /artifacts/gallery`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactGalleryResponse {
    /// Most recently saved first.
    pub artifacts: Vec<ArtifactGalleryEntryResponse>,
}

/// The caller's team's gallery: the artifacts its members listed that the
/// caller can open, most recently saved first.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/gallery",
    operation_id = "get_artifact_gallery",
    responses(
        (status = 200, body = ArtifactGalleryResponse),
        (status = 401, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn gallery_handler<T, D, Svc, Auth>(
    State(state): State<GalleryRouterState<T, D, Svc, Auth>>,
    access: OptionalMacroUserTeamExtractorV2<MemberTeamRole, Svc, Auth>,
) -> Result<Json<ArtifactGalleryResponse>, ArtifactError>
where
    T: GalleryApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    // A caller on no team has an empty gallery, not a refusal, so a program
    // can look before writing a page whoever runs it.
    let Some(receipt) = access.entity_access_receipt else {
        return Ok(Json(ArtifactGalleryResponse {
            artifacts: Vec::new(),
        }));
    };
    let artifacts = state.service.gallery(&receipt).await?;
    Ok(Json(ArtifactGalleryResponse {
        artifacts: artifacts.into_iter().map(Into::into).collect(),
    }))
}

/// Whether the artifact is listed in its team's gallery. Its recorded owner
/// only.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/gallery",
    operation_id = "get_artifact_gallery_listing",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 200, body = ArtifactGalleryListing),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn get_listing_handler<T, D, Svc, Auth>(
    State(state): State<GalleryRouterState<T, D, Svc, Auth>>,
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
) -> Result<Json<ArtifactGalleryListing>, ArtifactError>
where
    T: GalleryApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let listed = state.service.listed(&access.entity_access_receipt).await?;
    Ok(Json(ArtifactGalleryListing { listed }))
}

/// List or unlist the artifact in its team's gallery. Its recorded owner, a
/// person in the app, only. Listing shares it with the owner's team at Can
/// view when the team had no share of it; unlisting removes a share listing
/// made, while it is still Can view.
#[utoipa::path(
    tag = "artifacts",
    put,
    path = "/artifacts/{document_id}/gallery",
    operation_id = "set_artifact_gallery_listing",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = ArtifactGalleryListing,
    responses(
        (status = 200, body = ArtifactGalleryListing),
        (status = 400, description = "The owner is not on a team", body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, fields(listed = request.listed))]
pub async fn set_listing_handler<T, D, Svc, Auth>(
    State(state): State<GalleryRouterState<T, D, Svc, Auth>>,
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
    Json(request): Json<ArtifactGalleryListing>,
) -> Result<Json<ArtifactGalleryListing>, ArtifactError>
where
    T: GalleryApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let listed = state
        .service
        .set_listed(&access.entity_access_receipt, request.listed)
        .await?;
    Ok(Json(ArtifactGalleryListing { listed }))
}

/// The OpenAPI description of the gallery routes.
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(gallery_handler, get_listing_handler, set_listing_handler),
    components(schemas(
        ArtifactGalleryListing,
        ArtifactGalleryEntryResponse,
        ArtifactGalleryResponse,
    ))
)]
pub struct GalleryApiDoc;

/// The gallery routes, to nest at `/artifacts` beside
/// [`crate::inbound::axum_router::artifacts_router`].
pub fn gallery_router<T, D, Svc, Auth, S>(state: GalleryRouterState<T, D, Svc, Auth>) -> Router<S>
where
    T: GalleryApi,
    D: ArtifactDocumentContext,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    // Listing shares the artifact with a team: a person's decision, in the
    // app, never a program's. Reading it goes with it.
    let listing_routes = Router::new()
        .route(
            "/{document_id}/gallery",
            get(get_listing_handler::<T, D, Svc, Auth>).put(set_listing_handler::<T, D, Svc, Auth>),
        )
        .route_layer(middleware::from_fn_with_state(
            state.authorization_state.clone(),
            person_only::<Auth>,
        ))
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(&state.documents),
            load_artifact_document::<D>,
        ));
    Router::new()
        .route("/gallery", get(gallery_handler::<T, D, Svc, Auth>))
        .merge(listing_routes)
        .with_state(state)
}
