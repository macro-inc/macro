//! `/artifacts/{document_id}/shared`: the Access tab's shared reads, the
//! owner's approvals, and the stored answers pages read.
//!
//! Previewing, approving, revoking and refreshing are a person's decisions:
//! any program (an agent's code, a routine, an artifact's page) is refused,
//! whatever its access. Serving answers the same contract to a viewer here and to a
//! public-link visitor through [`served_read_response`].

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::extract::{FromRef, Path, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use entity_access::domain::models::EntityAccessReceipt;
use entity_access::domain::ports::EntityAccessService;
use entity_access::inbound::axum_extractors::DocumentAccessExtractor;
use macro_authorization::{
    MacroAuthorizationExtractor, MacroAuthorizationService, MacroAuthorizationState, UserOnly,
    is_program_run,
};
use model_error_response::ErrorResponse;
use models_permissions::share_permission::access_level::{OwnerAccessLevel, ViewAccessLevel};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::domain::api::ArtifactsApi;
use crate::domain::error::ArtifactError;
use crate::domain::models::Audience;
use crate::domain::shared_reads::api::{SharedReadReader, SharedReadsApi};
use crate::domain::shared_reads::models::{
    ExposingArtifact, GrantConfig, Person, PublicVisitor, ServedRead, SharedReadPreview,
    SharedReadState, SharedReadStatus, SharedReadsOverview,
};
use crate::domain::token::ContentTokens;
use crate::inbound::axum_router::PublicLimiter;
use crate::inbound::axum_router::public::SHARED_READS;
use crate::inbound::axum_router::{
    ArtifactDocumentContext, SharedReadErrorCode, SharedReadErrorResponse,
};
use ip_extractor::ClientIp;
use rate_limit::RateLimitKey;

/// State for the shared-read routes.
pub struct SharedReadsRouterState<T, D, Svc, Auth> {
    /// The use cases.
    pub service: Arc<T>,
    /// Loads the document a route names.
    pub documents: Arc<D>,
    /// Entity access, for receipts.
    pub access_service: Arc<Svc>,
    /// Request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
    /// Verifies a public-link visitor's content token, their only claim to
    /// the artifact's shared reads.
    pub tokens: ContentTokens,
    /// Limits a visitor's shared reads per artifact and address, as the
    /// public link's other routes are limited.
    pub limiter: Arc<dyn PublicLimiter>,
    /// Tells a signed-in caller with their own view from one here only by
    /// the public link, who reads shared answers through the public page.
    pub audience: Arc<dyn ViewerAudience>,
}

/// Whether a signed-in caller gets their own view of an artifact or the
/// visitor's ([`ArtifactsApi::audience`]), held by the router state without
/// a type parameter.
pub trait ViewerAudience: Send + Sync + 'static {
    /// The receipt's caller's audience.
    fn audience<'a>(
        &'a self,
        receipt: &'a EntityAccessReceipt<ViewAccessLevel>,
    ) -> Pin<Box<dyn Future<Output = Result<Audience, ArtifactError>> + Send + 'a>>;
}

impl<A: ArtifactsApi> ViewerAudience for A {
    fn audience<'a>(
        &'a self,
        receipt: &'a EntityAccessReceipt<ViewAccessLevel>,
    ) -> Pin<Box<dyn Future<Output = Result<Audience, ArtifactError>> + Send + 'a>> {
        Box::pin(ArtifactsApi::audience(self, receipt))
    }
}

impl<T, D, Svc, Auth> Clone for SharedReadsRouterState<T, D, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            documents: Arc::clone(&self.documents),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
            tokens: self.tokens.clone(),
            limiter: Arc::clone(&self.limiter),
            audience: Arc::clone(&self.audience),
        }
    }
}

impl<T, D, Svc, Auth> FromRef<SharedReadsRouterState<T, D, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &SharedReadsRouterState<T, D, Svc, Auth>) -> Self {
        Arc::clone(&state.access_service)
    }
}

impl<T, D, Svc, Auth> FromRef<SharedReadsRouterState<T, D, Svc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &SharedReadsRouterState<T, D, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// A person, by name.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedReadPersonResponse {
    /// Their user id.
    pub user_id: String,
    /// Their name.
    pub name: String,
}

impl From<Person> for SharedReadPersonResponse {
    fn from(person: Person) -> Self {
        Self {
            user_id: person.user_id.as_ref().to_owned(),
            name: person.name,
        }
    }
}

/// One shared read, as the Access tab lists it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedReadResponse {
    /// The name the page asks for.
    pub name: String,
    /// Where it stands.
    pub status: SharedReadStatus,
    /// The saved query the current version declares.
    pub declared_query_id: Option<Uuid>,
    /// The saved query approved and served.
    pub granted_query_id: Option<Uuid>,
    /// Whether the served answer is frozen.
    pub frozen: Option<bool>,
    /// Whether a read kept up to date stays current while the artifact's
    /// public page serves; otherwise that page holds the rows it had.
    pub current_on_public_link: Option<bool>,
    /// When it was approved.
    pub approved_at: Option<DateTime<Utc>>,
    /// The database the served query reads.
    pub database_name: Option<String>,
    /// How many rows the served answer has.
    pub row_count: Option<u64>,
    /// When the served answer was run.
    pub refreshed_at: Option<DateTime<Utc>>,
}

impl From<SharedReadState> for SharedReadResponse {
    fn from(state: SharedReadState) -> Self {
        Self {
            name: state.name,
            status: state.status,
            declared_query_id: state.declared_query,
            granted_query_id: state.grant.as_ref().map(|grant| grant.saved_query),
            frozen: state.grant.as_ref().map(|grant| grant.config.frozen),
            current_on_public_link: state
                .grant
                .as_ref()
                .map(|grant| grant.config.current_on_public_link),
            approved_at: state.grant.as_ref().map(|grant| grant.approved_at),
            database_name: state.database_name,
            row_count: state.row_count,
            refreshed_at: state.refreshed_at,
        }
    }
}

/// `GET /artifacts/{document_id}/shared`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedReadsResponse {
    /// The recorded owner, who approves; absent when a team owns it.
    pub owner: Option<SharedReadPersonResponse>,
    /// Whether the caller is that owner.
    pub caller_is_owner: bool,
    /// How many people can open the artifact now.
    pub audience: u64,
    /// Every read declared or served.
    pub reads: Vec<SharedReadResponse>,
}

impl From<SharedReadsOverview> for SharedReadsResponse {
    fn from(overview: SharedReadsOverview) -> Self {
        Self {
            owner: overview.owner.map(Into::into),
            caller_is_owner: overview.caller_is_owner,
            audience: overview.audience,
            reads: overview.reads.into_iter().map(Into::into).collect(),
        }
    }
}

/// Who gains a read.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedReadExposureResponse {
    /// People who can open the artifact and not the database.
    pub cannot_open: u64,
    /// People who can open the artifact.
    pub audience: u64,
}

/// `GET /artifacts/{document_id}/shared/{name}/preview`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedReadPreviewResponse {
    /// The name the page asks for.
    pub name: String,
    /// The declared saved query; approve it by this id.
    pub saved_query_id: Uuid,
    /// The database it reads.
    pub database_name: String,
    /// Its answer today, with the owner's access: columns and rows.
    #[schema(value_type = Object)]
    pub result: serde_json::Value,
    /// How many rows it has.
    pub row_count: u64,
    /// Who gains it: advice, counted now.
    pub exposure: SharedReadExposureResponse,
}

impl From<SharedReadPreview> for SharedReadPreviewResponse {
    fn from(preview: SharedReadPreview) -> Self {
        Self {
            name: preview.name,
            saved_query_id: preview.saved_query,
            database_name: preview.database_name,
            row_count: preview.answer.row_count,
            result: preview.answer.result,
            exposure: SharedReadExposureResponse {
                cannot_open: preview.exposure.cannot_open,
                audience: preview.exposure.audience,
            },
        }
    }
}

/// `POST /artifacts/{document_id}/shared/{name}/approve`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApproveSharedReadRequest {
    /// The saved query the owner reviewed; refused with 409 when the artifact
    /// now declares another.
    pub saved_query_id: Uuid,
    /// Store today's answer once and never re-run it.
    #[serde(default)]
    pub frozen: bool,
    /// Keep a read that is not frozen up to date even while the artifact's
    /// public page serves. Off by default: a public link holds the rows a
    /// read had, so a visitor never sees rows that match later.
    #[serde(default)]
    pub current_on_public_link: bool,
}

/// Who shared a read.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedByResponse {
    /// Their name.
    pub name: String,
}

/// `GET /artifacts/{document_id}/shared/{name}`: the stored answer.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServedSharedReadResponse {
    /// The answer: columns, rows, row count and whether a read was cut short.
    #[schema(value_type = Object)]
    pub result: serde_json::Value,
    /// Who shared it.
    pub shared_by: SharedByResponse,
    /// When the answer was run.
    pub refreshed_at: DateTime<Utc>,
    /// Whether it is frozen.
    pub frozen: bool,
}

impl From<ServedRead> for ServedSharedReadResponse {
    fn from(served: ServedRead) -> Self {
        Self {
            result: served.answer.result,
            shared_by: SharedByResponse {
                name: served.shared_by.name,
            },
            refreshed_at: served.refreshed_at,
            frozen: served.frozen,
        }
    }
}

/// One artifact serving reads of a database.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExposingArtifactResponse {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// Its live reads of the database.
    pub reads: Vec<String>,
}

/// `GET /artifacts/databases/{database_id}/exposing`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExposingArtifactsResponse {
    /// The artifacts, by name.
    pub artifacts: Vec<ExposingArtifactResponse>,
}

impl From<ExposingArtifact> for ExposingArtifactResponse {
    fn from(artifact: ExposingArtifact) -> Self {
        Self {
            document_id: artifact.document_id,
            name: artifact.name,
            reads: artifact.reads,
        }
    }
}

#[derive(Deserialize)]
struct ReadPath {
    #[expect(dead_code, reason = "the document is loaded by the middleware")]
    document_id: String,
    name: String,
}

/// The stored answer of `name` for `reader`, as the serving contract
/// answers it. The public-link route calls this with a verified visitor, so
/// both paths answer the same body and the same typed refusals.
pub async fn served_read_response<T: SharedReadsApi>(
    service: &T,
    reader: SharedReadReader<'_>,
    name: &str,
) -> Response {
    match service.serve(reader, name).await {
        Ok(served) => Json(ServedSharedReadResponse::from(served)).into_response(),
        Err(error) => error.into_response(),
    }
}

/// Refuses any program (an agent's code, a routine run, an artifact's page)
/// whatever its access, and every credential but the person's own session:
/// an API key, an SDK or MCP token, or an account manager's credential.
/// Approving, revoking and refreshing are a person's decisions, and a
/// preview shows rows read with the owner's own access before anyone agreed
/// to share them, so a page the owner opens must not read it.
pub(crate) async fn person_only<Auth: MacroAuthorizationService>(
    State(authorization): State<MacroAuthorizationState<Auth>>,
    request: Request,
    next: Next,
) -> Response {
    let (mut parts, body) = request.into_parts();
    let caller = match MacroAuthorizationExtractor::<Auth, UserOnly>::from_request_parts(
        &mut parts,
        &authorization,
    )
    .await
    {
        Ok(caller) => caller,
        Err(rejection) => return rejection.into_response(),
    };
    if !caller.authorization.is_human_session()
        || is_program_run(caller.authorization.attribution(), &parts.headers)
    {
        return ArtifactError::NotArtifactOwner.into_response();
    }
    next.run(Request::from_parts(parts, body)).await
}

async fn load_artifact_document<T, D, Svc, Auth>(
    State(state): State<SharedReadsRouterState<T, D, Svc, Auth>>,
    Path(params): Path<BTreeMap<String, String>>,
    mut request: Request,
    next: Next,
) -> Response
where
    T: SharedReadsApi,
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

/// The artifact's shared reads: what each shows and where it stands. Not
/// for someone here only by the public link: it names the owner and their
/// databases.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/shared",
    operation_id = "list_artifact_shared_reads",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 200, body = SharedReadsResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, description = "Only the artifact's link lets the caller in", body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn list_shared_reads_handler<T, D, Svc, Auth>(
    State(state): State<SharedReadsRouterState<T, D, Svc, Auth>>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<SharedReadsResponse>, ArtifactError>
where
    T: SharedReadsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    if state
        .audience
        .audience(&access.entity_access_receipt)
        .await?
        == Audience::Visitor
    {
        return Err(ArtifactError::LinkOnly);
    }
    let overview = state
        .service
        .overview(&access.entity_access_receipt)
        .await?;
    Ok(Json(overview.into()))
}

/// The stored answer of one shared read, for anyone who can view the
/// artifact. Never runs a query.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/shared/{name}",
    operation_id = "get_artifact_shared_read",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The shared read's name"),
    ),
    responses(
        (status = 200, body = ServedSharedReadResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, description = "Not shared", body = SharedReadErrorResponse),
        (status = 409, description = "Waiting for the owner's approval", body = SharedReadErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn get_shared_read_handler<T, D, Svc, Auth>(
    State(state): State<SharedReadsRouterState<T, D, Svc, Auth>>,
    Path(path): Path<ReadPath>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Response
where
    T: SharedReadsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    // Someone here only by the public link reads as a visitor, through the
    // public page, which also checks the link still serves.
    match state.audience.audience(&access.entity_access_receipt).await {
        Ok(Audience::Viewer) => {}
        Ok(Audience::Visitor) => return ArtifactError::LinkOnly.into_response(),
        Err(error) => return error.into_response(),
    }
    served_read_response(
        state.service.as_ref(),
        SharedReadReader::Viewer(&access.entity_access_receipt),
        &path.name,
    )
    .await
}

/// `POST /artifacts/{document_id}/public/shared/{name}`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VisitorSharedReadRequest {
    /// The content token the public link issued for this artifact (the
    /// `token` of `POST /artifacts/{document_id}/public`), whose viewer is a
    /// visitor. A signed-in viewer's token is refused here.
    pub token: String,
}

/// The stored answer of one shared read, for a visitor on the artifact's
/// public link. The visitor proves nothing but the content token the public
/// link gave them for this artifact, sent in the body so it never reaches a
/// URL or a log; the answer and its refusals are those of
/// `GET /artifacts/{document_id}/shared/{name}`. Never runs a query.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/public/shared/{name}",
    operation_id = "get_public_artifact_shared_read",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The shared read's name"),
    ),
    request_body = VisitorSharedReadRequest,
    responses(
        (status = 200, body = ServedSharedReadResponse),
        (status = 401, description = "The token is not a live visitor token for this artifact", body = ErrorResponse),
        (status = 404, description = "Not shared", body = SharedReadErrorResponse),
        (status = 409, description = "Waiting for the owner's approval", body = SharedReadErrorResponse),
        (status = 429, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, fields(document_id = %path.document_id))]
async fn visitor_shared_read_handler<T, D, Svc, Auth>(
    State(state): State<SharedReadsRouterState<T, D, Svc, Auth>>,
    Path(path): Path<VisitorReadPath>,
    address: ClientIp,
    Json(request): Json<VisitorSharedReadRequest>,
) -> Response
where
    T: SharedReadsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let key = RateLimitKey::builder(&"artifact-public-shared-reads")
        .append(&path.document_id)
        .append(&address.origin_ip())
        .finish();
    if let Err(error) = state.limiter.spend(key, SHARED_READS).await {
        return error.into_response();
    }
    if let Err(error) = state
        .tokens
        .verify_visitor(&request.token, &path.document_id, Utc::now())
    {
        return error.into_response();
    }
    let visitor = PublicVisitor::verified_for(path.document_id.as_str());
    served_read_response(
        state.service.as_ref(),
        SharedReadReader::Visitor(&visitor),
        &path.name,
    )
    .await
}

#[derive(Deserialize)]
struct VisitorReadPath {
    document_id: String,
    name: String,
}

/// What approving a declared read would share, and who gains it. Owner only.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/shared/{name}/preview",
    operation_id = "preview_artifact_shared_read",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The shared read's name"),
    ),
    responses(
        (status = 200, body = SharedReadPreviewResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 422, description = "The answer is more than a shared read holds", body = SharedReadErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn preview_shared_read_handler<T, D, Svc, Auth>(
    State(state): State<SharedReadsRouterState<T, D, Svc, Auth>>,
    Path(path): Path<ReadPath>,
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
) -> Result<Json<SharedReadPreviewResponse>, ArtifactError>
where
    T: SharedReadsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let preview = state
        .service
        .preview(&access.entity_access_receipt, &path.name)
        .await?;
    Ok(Json(preview.into()))
}

/// Share a declared read with everyone who can open the artifact. Only its
/// recorded owner, in person, holding Owner on the query's database.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/shared/{name}/approve",
    operation_id = "approve_artifact_shared_read",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The shared read's name"),
    ),
    request_body = ApproveSharedReadRequest,
    responses(
        (status = 200, body = SharedReadResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 422, description = "The answer is more than a shared read holds", body = SharedReadErrorResponse),
        (status = 409, description = "The artifact now declares another query", body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn approve_shared_read_handler<T, D, Svc, Auth>(
    State(state): State<SharedReadsRouterState<T, D, Svc, Auth>>,
    Path(path): Path<ReadPath>,
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
    Json(request): Json<ApproveSharedReadRequest>,
) -> Result<Json<SharedReadResponse>, ArtifactError>
where
    T: SharedReadsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let state = state
        .service
        .approve(
            &access.entity_access_receipt,
            &path.name,
            request.saved_query_id,
            GrantConfig {
                frozen: request.frozen,
                current_on_public_link: request.current_on_public_link,
            },
            Utc::now(),
        )
        .await?;
    Ok(Json(state.into()))
}

/// Stop sharing a read. Owner only, in person.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/shared/{name}/revoke",
    operation_id = "revoke_artifact_shared_read",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The shared read's name"),
    ),
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn revoke_shared_read_handler<T, D, Svc, Auth>(
    State(state): State<SharedReadsRouterState<T, D, Svc, Auth>>,
    Path(path): Path<ReadPath>,
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
) -> Result<StatusCode, ArtifactError>
where
    T: SharedReadsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    state
        .service
        .revoke(&access.entity_access_receipt, &path.name, Utc::now())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Re-run a kept-up-to-date read now, as its approver. Owner only.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/shared/{name}/refresh",
    operation_id = "refresh_artifact_shared_read",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("name" = String, Path, description = "The shared read's name"),
    ),
    responses(
        (status = 200, body = SharedReadResponse),
        (status = 400, description = "The read is frozen", body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 422, description = "The answer is more than a shared read holds", body = SharedReadErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn refresh_shared_read_handler<T, D, Svc, Auth>(
    State(state): State<SharedReadsRouterState<T, D, Svc, Auth>>,
    Path(path): Path<ReadPath>,
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
) -> Result<Json<SharedReadResponse>, ArtifactError>
where
    T: SharedReadsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let state = state
        .service
        .refresh(&access.entity_access_receipt, &path.name, Utc::now())
        .await?;
    Ok(Json(state.into()))
}

/// The artifacts serving reads of a database, for its share dialog. Needs
/// view on the database.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/databases/{database_id}/exposing",
    operation_id = "list_artifacts_exposing_database",
    params(("database_id" = Uuid, Path, description = "The database")),
    responses(
        (status = 200, body = ExposingArtifactsResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, fields(database_id = %database_id))]
pub async fn exposing_handler<T, D, Svc, Auth>(
    State(state): State<SharedReadsRouterState<T, D, Svc, Auth>>,
    Path(database_id): Path<Uuid>,
    caller: MacroAuthorizationExtractor<Auth, UserOnly>,
) -> Result<Json<ExposingArtifactsResponse>, ArtifactError>
where
    T: SharedReadsApi,
    Auth: MacroAuthorizationService,
{
    let artifacts = state
        .service
        .exposing(&caller.authorization.macro_user_id, database_id)
        .await?;
    Ok(Json(ExposingArtifactsResponse {
        artifacts: artifacts.into_iter().map(Into::into).collect(),
    }))
}

/// The OpenAPI description of the shared-read routes.
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        list_shared_reads_handler,
        get_shared_read_handler,
        visitor_shared_read_handler,
        preview_shared_read_handler,
        approve_shared_read_handler,
        revoke_shared_read_handler,
        refresh_shared_read_handler,
        exposing_handler,
    ),
    components(schemas(
        SharedReadsResponse,
        SharedReadResponse,
        SharedReadPersonResponse,
        SharedReadStatus,
        SharedReadPreviewResponse,
        SharedReadExposureResponse,
        ApproveSharedReadRequest,
        VisitorSharedReadRequest,
        ServedSharedReadResponse,
        SharedByResponse,
        SharedReadErrorResponse,
        SharedReadErrorCode,
        ExposingArtifactsResponse,
        ExposingArtifactResponse,
    ))
)]
pub struct SharedReadsApiDoc;

/// The shared-read routes, to nest at `/artifacts` beside
/// [`crate::inbound::axum_router::artifacts_router`].
pub fn shared_reads_router<T, D, Svc, Auth, S>(
    state: SharedReadsRouterState<T, D, Svc, Auth>,
) -> Router<S>
where
    T: SharedReadsApi,
    D: ArtifactDocumentContext,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    // The owner's decisions and the preview they read first: a person's, in
    // the app, never a program's.
    let owner_routes = Router::new()
        .route(
            "/{document_id}/shared/{name}/preview",
            get(preview_shared_read_handler::<T, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/shared/{name}/approve",
            post(approve_shared_read_handler::<T, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/shared/{name}/revoke",
            post(revoke_shared_read_handler::<T, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/shared/{name}/refresh",
            post(refresh_shared_read_handler::<T, D, Svc, Auth>),
        )
        .route_layer(middleware::from_fn_with_state(
            state.authorization_state.clone(),
            person_only::<Auth>,
        ));
    let document_routes = Router::new()
        .route(
            "/{document_id}/shared",
            get(list_shared_reads_handler::<T, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/shared/{name}",
            get(get_shared_read_handler::<T, D, Svc, Auth>),
        )
        .merge(owner_routes)
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            load_artifact_document::<T, D, Svc, Auth>,
        ));

    // A visitor brings no credential, so no document is loaded for an access
    // check; the handler verifies their token for this artifact instead.
    Router::new()
        .route(
            "/databases/{database_id}/exposing",
            get(exposing_handler::<T, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/public/shared/{name}",
            post(visitor_shared_read_handler::<T, D, Svc, Auth>),
        )
        .merge(document_routes)
        .with_state(state)
}

#[cfg(test)]
mod test;
