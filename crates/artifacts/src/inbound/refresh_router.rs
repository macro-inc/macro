//! `/artifacts/{document_id}/refresh`: the routines a page may ask to run
//! now, the owner's approvals of them, and the page's requests.
//!
//! Previewing, approving and revoking are a person's decisions: any program
//! is refused, whatever its access. A page's request and the run's status
//! take View on the artifact from someone with their own view of it, never a
//! visitor on its public link: the run is the owner's routine, and the page
//! passes it nothing.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{FromRef, Path, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use entity_access::domain::ports::EntityAccessService;
use entity_access::inbound::axum_extractors::DocumentAccessExtractor;
use macro_authorization::{MacroAuthorizationService, MacroAuthorizationState};
use model_error_response::ErrorResponse;
use models_permissions::share_permission::access_level::{OwnerAccessLevel, ViewAccessLevel};
use rate_limit::{RateLimitConfig, RateLimitKey};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::domain::error::ArtifactError;
use crate::domain::models::{Audience, RefreshDeclaration};
use crate::domain::refresh::api::RefreshApi;
use crate::domain::refresh::models::{
    RefreshAnswer, RefreshOutcome, RefreshOverview, RefreshPreview, RefreshRunStatus, RefreshState,
    RefreshStatus,
};
use crate::inbound::axum_router::{
    ArtifactDocumentContext, PublicLimiter, RefreshErrorCode, RefreshErrorResponse,
};
use crate::inbound::shared_reads_router::{SharedReadPersonResponse, ViewerAudience, person_only};

/// How many refreshes one viewer may ask of one artifact in a window. The
/// gap holds the runs to one per gap; this only stops a page that loops.
const REQUESTS: RateLimitConfig = RateLimitConfig {
    max_count: 120,
    window: Duration::from_secs(10 * 60),
};

/// State for the refresh routes.
pub struct RefreshRouterState<T, D, Svc, Auth> {
    /// The use cases.
    pub service: Arc<T>,
    /// Loads the document a route names.
    pub documents: Arc<D>,
    /// Entity access, for receipts.
    pub access_service: Arc<Svc>,
    /// Request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
    /// Limits a viewer's requests per artifact.
    pub limiter: Arc<dyn PublicLimiter>,
    /// Tells a signed-in caller with their own view from one here only by
    /// the public link, who starts nothing.
    pub audience: Arc<dyn ViewerAudience>,
}

impl<T, D, Svc, Auth> Clone for RefreshRouterState<T, D, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            documents: Arc::clone(&self.documents),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
            limiter: Arc::clone(&self.limiter),
            audience: Arc::clone(&self.audience),
        }
    }
}

impl<T, D, Svc, Auth> FromRef<RefreshRouterState<T, D, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &RefreshRouterState<T, D, Svc, Auth>) -> Self {
        Arc::clone(&state.access_service)
    }
}

impl<T, D, Svc, Auth> FromRef<RefreshRouterState<T, D, Svc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &RefreshRouterState<T, D, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// A declared or approved routine and its gap.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefreshTermsResponse {
    /// The routine.
    pub routine_id: Uuid,
    /// The shortest time between runs, in seconds.
    pub gap_seconds: u32,
}

impl From<RefreshDeclaration> for RefreshTermsResponse {
    fn from(declared: RefreshDeclaration) -> Self {
        Self {
            routine_id: declared.routine,
            gap_seconds: declared.gap_seconds,
        }
    }
}

/// One refresh as the Access tab lists it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefreshResponse {
    /// The name the page asks for.
    pub name: String,
    /// Where it stands.
    pub status: RefreshStatus,
    /// What the current version declares.
    pub declared: Option<RefreshTermsResponse>,
    /// What the owner approved, while it serves.
    pub approved: Option<RefreshTermsResponse>,
    /// When the owner approved it.
    pub approved_at: Option<DateTime<Utc>>,
    /// The served routine's name.
    pub routine_name: Option<String>,
    /// When the served routine last ran.
    pub last_run_at: Option<DateTime<Utc>>,
}

impl From<RefreshState> for RefreshResponse {
    fn from(state: RefreshState) -> Self {
        Self {
            name: state.name,
            status: state.status,
            declared: state.declared.map(Into::into),
            approved: state.grant.as_ref().map(|grant| RefreshTermsResponse {
                routine_id: grant.routine_id,
                gap_seconds: grant.config.gap_seconds,
            }),
            approved_at: state.grant.map(|grant| grant.approved_at),
            routine_name: state.routine_name,
            last_run_at: state.last_run_at,
        }
    }
}

/// An artifact's refreshes, for its Access tab.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefreshesResponse {
    /// The recorded owner, the only person who approves.
    pub owner: Option<SharedReadPersonResponse>,
    /// Whether the caller is that owner.
    pub caller_is_owner: bool,
    /// Every refresh the current version declares or a live grant serves.
    pub refreshes: Vec<RefreshResponse>,
}

impl From<RefreshOverview> for RefreshesResponse {
    fn from(overview: RefreshOverview) -> Self {
        Self {
            owner: overview.owner.map(|owner| SharedReadPersonResponse {
                user_id: owner.user_id.as_ref().to_owned(),
                name: owner.name,
            }),
            caller_is_owner: overview.caller_is_owner,
            refreshes: overview.refreshes.into_iter().map(Into::into).collect(),
        }
    }
}

/// What approving a refresh would let pages run.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefreshPreviewResponse {
    /// The name the page asks for.
    pub name: String,
    /// The declared routine.
    pub routine_id: Uuid,
    /// The declared gap, in seconds.
    pub gap_seconds: u32,
    /// The routine's name.
    pub routine_name: String,
    /// The apps it lists, by name.
    pub apps: Vec<String>,
    /// Whether a step hands the run to a model, billed to the owner.
    pub has_agent_step: bool,
    /// Whether it runs on its own triggers; a page's request needs it too.
    pub enabled: bool,
    /// When it last ran.
    pub last_run_at: Option<DateTime<Utc>>,
}

impl From<RefreshPreview> for RefreshPreviewResponse {
    fn from(preview: RefreshPreview) -> Self {
        Self {
            name: preview.name,
            routine_id: preview.routine_id,
            gap_seconds: preview.gap_seconds,
            routine_name: preview.routine.name,
            apps: preview.routine.apps,
            has_agent_step: preview.routine.has_agent_step,
            enabled: preview.routine.enabled,
            last_run_at: preview.routine.last_started_at,
        }
    }
}

/// The owner's approval: the routine and gap the dialog showed, which must
/// still be what the artifact declares.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApproveRefreshRequest {
    /// The routine shown.
    pub routine_id: Uuid,
    /// The gap shown, in seconds.
    pub gap_seconds: u32,
}

/// What a page's request did.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefreshAnswerResponse {
    /// What happened.
    pub outcome: RefreshOutcome,
    /// When the routine's latest run started, before this request.
    pub last_run_at: Option<DateTime<Utc>>,
}

impl From<RefreshAnswer> for RefreshAnswerResponse {
    fn from(answer: RefreshAnswer) -> Self {
        Self {
            outcome: answer.outcome,
            last_run_at: answer.last_run_at,
        }
    }
}

/// Where a refresh's routine stands.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefreshRunStatusResponse {
    /// When the routine's latest run started.
    pub last_run_at: Option<DateTime<Utc>>,
    /// Whether a run is in progress.
    pub running: bool,
}

impl From<RefreshRunStatus> for RefreshRunStatusResponse {
    fn from(status: RefreshRunStatus) -> Self {
        Self {
            last_run_at: status.last_run_at,
            running: status.running,
        }
    }
}

#[derive(Deserialize)]
struct RefreshPath {
    #[expect(dead_code, reason = "the document is loaded by the middleware")]
    document_id: String,
    name: String,
}

async fn load_artifact_document<T, D, Svc, Auth>(
    State(state): State<RefreshRouterState<T, D, Svc, Auth>>,
    Path(params): Path<BTreeMap<String, String>>,
    mut request: Request,
    next: Next,
) -> Response
where
    T: RefreshApi,
    D: ArtifactDocumentContext,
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

/// Refuses someone here only by the public link: nothing runs for a
/// visitor.
async fn own_view<T, D, Svc, Auth>(
    state: &RefreshRouterState<T, D, Svc, Auth>,
    access: &DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<(), ArtifactError>
where
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    match state
        .audience
        .audience(&access.entity_access_receipt)
        .await?
    {
        Audience::Viewer => Ok(()),
        Audience::Visitor => Err(ArtifactError::LinkOnly),
    }
}

/// The artifact's refreshes: which routine each runs and where it stands.
/// Not for someone here only by the public link: it names the owner's
/// routines.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/refresh",
    operation_id = "list_artifact_refreshes",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 200, body = RefreshesResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, description = "Only the artifact's link lets the caller in", body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn list_refreshes_handler<T, D, Svc, Auth>(
    State(state): State<RefreshRouterState<T, D, Svc, Auth>>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<RefreshesResponse>, ArtifactError>
where
    T: RefreshApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    own_view(&state, &access).await?;
    let overview = state
        .service
        .overview(&access.entity_access_receipt)
        .await?;
    Ok(Json(overview.into()))
}

/// Ask for a refresh's routine to run now. It starts only once the approved
/// gap has passed since the routine's latest run; the request passes it
/// nothing.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/refresh/{name}",
    operation_id = "request_artifact_refresh",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The refresh's name"),
    ),
    responses(
        (status = 200, body = RefreshAnswerResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, description = "Here only by the public link", body = ErrorResponse),
        (status = 404, description = "Not a refresh of this artifact", body = RefreshErrorResponse),
        (status = 409, description = "Waiting for approval, paused, changed or refused", body = RefreshErrorResponse),
        (status = 429, body = ErrorResponse),
        (status = 503, description = "Routines are unavailable", body = RefreshErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn request_refresh_handler<T, D, Svc, Auth>(
    State(state): State<RefreshRouterState<T, D, Svc, Auth>>,
    Path(path): Path<RefreshPath>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<RefreshAnswerResponse>, ArtifactError>
where
    T: RefreshApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    own_view(&state, &access).await?;
    let receipt = &access.entity_access_receipt;
    let viewer = receipt
        .acting_user_id()
        .map(|user_id| user_id.as_ref().to_owned());
    state
        .limiter
        .spend(
            RateLimitKey::builder(&"artifact-refresh-requests")
                .append(&receipt.entity().entity_id)
                .append(&viewer)
                .finish(),
            REQUESTS,
        )
        .await?;
    let answer = state
        .service
        .request(receipt, &path.name, Utc::now())
        .await?;
    Ok(Json(answer.into()))
}

/// When a refresh's routine last ran and whether a run is in progress, for a
/// page waiting on one. Never the run's output.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/refresh/{name}",
    operation_id = "get_artifact_refresh_status",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The refresh's name"),
    ),
    responses(
        (status = 200, body = RefreshRunStatusResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, description = "Here only by the public link", body = ErrorResponse),
        (status = 404, description = "Not a refresh of this artifact", body = RefreshErrorResponse),
        (status = 409, description = "Waiting for approval, paused or changed", body = RefreshErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn refresh_status_handler<T, D, Svc, Auth>(
    State(state): State<RefreshRouterState<T, D, Svc, Auth>>,
    Path(path): Path<RefreshPath>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<RefreshRunStatusResponse>, ArtifactError>
where
    T: RefreshApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    own_view(&state, &access).await?;
    let status = state
        .service
        .status(&access.entity_access_receipt, &path.name, Utc::now())
        .await?;
    Ok(Json(status.into()))
}

/// What approving a refresh would let pages run. Owner only, in person.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/refresh/{name}/preview",
    operation_id = "preview_artifact_refresh",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The refresh's name"),
    ),
    responses(
        (status = 200, body = RefreshPreviewResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, description = "Not the artifact's or the routine's owner", body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn preview_refresh_handler<T, D, Svc, Auth>(
    State(state): State<RefreshRouterState<T, D, Svc, Auth>>,
    Path(path): Path<RefreshPath>,
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
) -> Result<Json<RefreshPreviewResponse>, ArtifactError>
where
    T: RefreshApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let preview = state
        .service
        .preview(&access.entity_access_receipt, &path.name)
        .await?;
    Ok(Json(preview.into()))
}

/// Let pages run a refresh's routine. Owner only, in person; the routine
/// must be theirs, and the approval pins its current revision.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/refresh/{name}/approve",
    operation_id = "approve_artifact_refresh",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The refresh's name"),
    ),
    request_body = ApproveRefreshRequest,
    responses(
        (status = 200, body = RefreshResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, description = "Not the artifact's or the routine's owner", body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, description = "The artifact now declares another routine or gap", body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn approve_refresh_handler<T, D, Svc, Auth>(
    State(state): State<RefreshRouterState<T, D, Svc, Auth>>,
    Path(path): Path<RefreshPath>,
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
    Json(request): Json<ApproveRefreshRequest>,
) -> Result<Json<RefreshResponse>, ArtifactError>
where
    T: RefreshApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let state = state
        .service
        .approve(
            &access.entity_access_receipt,
            &path.name,
            request.routine_id,
            request.gap_seconds,
            Utc::now(),
        )
        .await?;
    Ok(Json(state.into()))
}

/// Stop letting pages run a refresh's routine. Owner only, in person.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/refresh/{name}/revoke",
    operation_id = "revoke_artifact_refresh",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The refresh's name"),
    ),
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn revoke_refresh_handler<T, D, Svc, Auth>(
    State(state): State<RefreshRouterState<T, D, Svc, Auth>>,
    Path(path): Path<RefreshPath>,
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
) -> Result<StatusCode, ArtifactError>
where
    T: RefreshApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    state
        .service
        .revoke(&access.entity_access_receipt, &path.name, Utc::now())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The OpenAPI description of the refresh routes.
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        list_refreshes_handler,
        request_refresh_handler,
        refresh_status_handler,
        preview_refresh_handler,
        approve_refresh_handler,
        revoke_refresh_handler,
    ),
    components(schemas(
        RefreshesResponse,
        RefreshResponse,
        RefreshTermsResponse,
        RefreshStatus,
        RefreshPreviewResponse,
        ApproveRefreshRequest,
        RefreshAnswerResponse,
        RefreshOutcome,
        RefreshRunStatusResponse,
        RefreshErrorResponse,
        RefreshErrorCode,
    ))
)]
pub struct RefreshApiDoc;

/// The refresh routes, to nest at `/artifacts` beside
/// [`crate::inbound::axum_router::artifacts_router`].
pub fn refresh_router<T, D, Svc, Auth, S>(state: RefreshRouterState<T, D, Svc, Auth>) -> Router<S>
where
    T: RefreshApi,
    D: ArtifactDocumentContext,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    // The owner's decisions and the preview they read first: a person's, in
    // the app, never a program's.
    let owner_routes = Router::new()
        .route(
            "/{document_id}/refresh/{name}/preview",
            get(preview_refresh_handler::<T, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/refresh/{name}/approve",
            post(approve_refresh_handler::<T, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/refresh/{name}/revoke",
            post(revoke_refresh_handler::<T, D, Svc, Auth>),
        )
        .route_layer(middleware::from_fn_with_state(
            state.authorization_state.clone(),
            person_only::<Auth>,
        ));
    Router::new()
        .route(
            "/{document_id}/refresh",
            get(list_refreshes_handler::<T, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/refresh/{name}",
            get(refresh_status_handler::<T, D, Svc, Auth>)
                .post(request_refresh_handler::<T, D, Svc, Auth>),
        )
        .merge(owner_routes)
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            load_artifact_document::<T, D, Svc, Auth>,
        ))
        .with_state(state)
}
