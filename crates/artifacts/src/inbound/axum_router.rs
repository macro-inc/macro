//! `/artifacts`: create, save, restore, read back and show artifacts, change
//! rows of an artifact's own database (`database`), and its public link, the
//! team policy behind it and reports of public pages (`public`).
//!
//! Access is the artifact document's: each route loads the document, refuses
//! anything that is not an artifact, and mints the receipt its use case
//! takes with the document access extractor. The public link's routes take
//! no credential; the service answers whether the link serves.

pub mod database;
pub mod public;
pub mod remix;
#[cfg(test)]
mod test;

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, FromRef, Path, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use chrono::{DateTime, Utc};
use entity_access::domain::ports::EntityAccessService;
use entity_access::inbound::axum_extractors::{
    DocumentAccessExtractor, ProjectBodyAccessLevelExtractorV2,
};
use entity_registry::{CreationPrincipalExtractor, NonUserOwners};
use macro_authorization::{MacroAuthorizationService, MacroAuthorizationState};
use model::document::DocumentBasic;
use model_error_response::ErrorResponse;
use models_permissions::share_permission::access_level::{EditAccessLevel, ViewAccessLevel};
use rate_limit::{RateLimitConfig, RateLimitKey, RateLimitService};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::api::ArtifactsApi;
use crate::domain::error::ArtifactError;
use crate::domain::models::{
    Artifact, ArtifactVersion, ArtifactView, CreateArtifact, Declares, FileContent, FileSource,
    PageInput, RuntimeVersion, Scene, StoredFile, VersionNumber, VersionSummary,
};
use crate::domain::refresh::models::{RefreshStop, RunRefusal};

/// The largest create or save body: inline base64 content for a page and its
/// assets.
pub const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;

/// Loads the artifact document a route names, for the access extractor.
pub trait ArtifactDocumentContext: Send + Sync + 'static {
    /// The document `document_id`, or `None` when it does not exist.
    fn load(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<DocumentBasic>, ArtifactError>> + Send;
}

/// State for the artifact routes.
pub struct ArtifactsRouterState<T, D, Svc, Auth, L> {
    /// The use cases.
    pub service: Arc<T>,
    /// Loads the document a route names.
    pub documents: Arc<D>,
    /// Entity access, for receipts.
    pub access_service: Arc<Svc>,
    /// Request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
    /// Who may own what a request creates.
    pub non_user_owners: NonUserOwners,
    /// Limits a page's writes per artifact and viewer, and a public link's
    /// requests per artifact and address.
    pub limiter: L,
}

impl<T, D, Svc, Auth, L: Clone> Clone for ArtifactsRouterState<T, D, Svc, Auth, L> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            documents: Arc::clone(&self.documents),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
            non_user_owners: self.non_user_owners,
            limiter: self.limiter.clone(),
        }
    }
}

impl<T, D, Svc, Auth, L> FromRef<ArtifactsRouterState<T, D, Svc, Auth, L>> for Arc<Svc> {
    fn from_ref(state: &ArtifactsRouterState<T, D, Svc, Auth, L>) -> Self {
        Arc::clone(&state.access_service)
    }
}

impl<T, D, Svc, Auth, L> FromRef<ArtifactsRouterState<T, D, Svc, Auth, L>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &ArtifactsRouterState<T, D, Svc, Auth, L>) -> Self {
        state.authorization_state.clone()
    }
}

impl<T, D, Svc, Auth, L> FromRef<ArtifactsRouterState<T, D, Svc, Auth, L>> for NonUserOwners {
    fn from_ref(state: &ArtifactsRouterState<T, D, Svc, Auth, L>) -> Self {
        state.non_user_owners
    }
}

/// One file of a save: its bytes, or the hash of bytes an earlier version of
/// this artifact stores.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactFileInput {
    /// Relative path, `/`-separated.
    pub path: String,
    /// The file's bytes, base64. Give this or `sha256`.
    #[serde(default)]
    pub content_base64: Option<String>,
    /// The SHA-256 of bytes an earlier version stores, to reuse them.
    #[serde(default)]
    pub sha256: Option<String>,
}

/// The page a save describes.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactPageRequest {
    /// Every file of the version, `index.html` included.
    pub files: Vec<ArtifactFileInput>,
    /// Entry points other than `index.html`.
    #[serde(default)]
    pub scenes: Vec<Scene>,
    /// The runtime contract to pin; the current one when omitted.
    #[serde(default)]
    pub runtime: Option<RuntimeVersion>,
    /// What the version declares.
    #[serde(default)]
    pub declares: Declares,
    /// What changed.
    #[serde(default)]
    pub message: Option<String>,
}

/// `POST /artifacts`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateArtifactRequest {
    /// The artifact's name.
    pub name: String,
    /// The folder to file it in.
    #[serde(default)]
    pub project_id: Option<uuid::Uuid>,
    /// Version 1.
    #[serde(flatten)]
    pub page: ArtifactPageRequest,
}

/// `POST /artifacts/{document_id}/versions`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PublishArtifactVersionRequest {
    /// The version this save was made from: the current one, or the save is
    /// refused with 409.
    pub base_version: VersionNumber,
    /// The new version.
    #[serde(flatten)]
    pub page: ArtifactPageRequest,
}

/// `POST /artifacts/{document_id}/versions/{number}/restore`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestoreArtifactVersionRequest {
    /// The current version, or the restore is refused with 409.
    pub base_version: VersionNumber,
    /// What the restore says in the history; "Restored version N" when
    /// omitted.
    #[serde(default)]
    pub message: Option<String>,
}

/// `POST /artifacts/{document_id}/view`.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ViewArtifactRequest {
    /// The version to show; the current one when omitted.
    #[serde(default)]
    pub version: Option<VersionNumber>,
    /// The scene to open; `index.html` when omitted.
    #[serde(default)]
    pub scene: Option<String>,
}

/// Who saved a version.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactPublisherResponse {
    /// The person.
    pub user_id: String,
    /// The bot that saved it for them.
    pub bot_id: Option<uuid::Uuid>,
}

/// A version with its file table.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactVersionResponse {
    /// Its number.
    pub number: VersionNumber,
    /// Path → stored file.
    pub files: BTreeMap<String, StoredFile>,
    /// Entry points other than `index.html`.
    pub scenes: Vec<Scene>,
    /// The runtime contract it pins.
    pub runtime: RuntimeVersion,
    /// What it declares.
    pub declares: Declares,
    /// What changed.
    pub message: Option<String>,
    /// Who saved it.
    pub publisher: ArtifactPublisherResponse,
    /// When.
    pub created_at: DateTime<Utc>,
}

impl From<ArtifactVersion> for ArtifactVersionResponse {
    fn from(version: ArtifactVersion) -> Self {
        Self {
            number: version.number,
            files: version.files,
            scenes: version.scenes,
            runtime: version.runtime,
            declares: version.declares,
            message: version.message,
            publisher: ArtifactPublisherResponse {
                user_id: version.publisher.user_id.as_ref().to_owned(),
                bot_id: version.publisher.bot_id.map(|bot| bot.as_uuid()),
            },
            created_at: version.created_at,
        }
    }
}

/// An artifact and the version it serves.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactResponse {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// The database it keeps its own data in, when it has one. Its owner
    /// opens it like any other database; everyone else reaches it through
    /// the artifact.
    #[schema(required = true)]
    pub database_id: Option<uuid::Uuid>,
    /// Where it was remixed from, when it is a remix.
    #[schema(required = true)]
    pub remixed_from: Option<ArtifactRemixOriginResponse>,
    /// The served version.
    pub current: ArtifactVersionResponse,
}

/// The artifact and version a remix was copied from.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactRemixOriginResponse {
    /// The artifact it was copied from; `null` once that one is deleted.
    #[schema(required = true)]
    pub document_id: Option<String>,
    /// The version copied.
    pub version: VersionNumber,
}

impl From<Artifact> for ArtifactResponse {
    fn from(artifact: Artifact) -> Self {
        Self {
            document_id: artifact.document_id,
            name: artifact.name,
            database_id: artifact.database_id,
            remixed_from: artifact
                .remixed_from
                .map(|origin| ArtifactRemixOriginResponse {
                    document_id: origin.document_id,
                    version: origin.version,
                }),
            current: artifact.current.into(),
        }
    }
}

/// A version in the history.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactVersionSummaryResponse {
    /// Its number.
    pub number: VersionNumber,
    /// What changed.
    pub message: Option<String>,
    /// Who saved it.
    pub publisher: ArtifactPublisherResponse,
    /// When.
    pub created_at: DateTime<Utc>,
    /// How many files it holds.
    pub file_count: u32,
    /// Their total size in bytes.
    pub total_size: u64,
}

/// `GET /artifacts/{document_id}/versions`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactVersionsResponse {
    /// Newest first.
    pub versions: Vec<ArtifactVersionSummaryResponse>,
}

impl From<VersionSummary> for ArtifactVersionSummaryResponse {
    fn from(summary: VersionSummary) -> Self {
        Self {
            number: summary.number,
            message: summary.message,
            publisher: ArtifactPublisherResponse {
                user_id: summary.publisher.user_id.as_ref().to_owned(),
                bot_id: summary.publisher.bot_id.map(|bot| bot.as_uuid()),
            },
            created_at: summary.created_at,
            file_count: summary.file_count,
            total_size: summary.total_size,
        }
    }
}

/// One file read back.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactFileContentResponse {
    /// Its path.
    pub path: String,
    /// Lowercase hex SHA-256.
    pub sha256: String,
    /// Size in bytes.
    pub size: u64,
    /// The content type it is served with.
    pub content_type: String,
    /// Its bytes, base64.
    pub content_base64: String,
}

/// `GET /artifacts/{document_id}/versions/{number}/files`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactFilesResponse {
    /// The version read.
    pub version: VersionNumber,
    /// Every file, by path.
    pub files: Vec<ArtifactFileContentResponse>,
}

impl From<FileContent> for ArtifactFileContentResponse {
    fn from(file: FileContent) -> Self {
        Self {
            path: file.path,
            sha256: file.file.sha256,
            size: file.file.size,
            content_type: file.file.content_type,
            content_base64: base64::engine::general_purpose::STANDARD.encode(file.bytes),
        }
    }
}

/// What a host needs to show a version.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactViewResponse {
    /// The version shown.
    pub version: VersionNumber,
    /// The scene opened.
    pub scene: Option<String>,
    /// The frame document to embed.
    pub frame_url: String,
    /// The page the frame loads, carrying the token.
    pub page_url: String,
    /// The content token, to renew in place before `expiresAt`.
    pub token: String,
    /// When the token stops working.
    pub expires_at: DateTime<Utc>,
}

impl From<ArtifactView> for ArtifactViewResponse {
    fn from(view: ArtifactView) -> Self {
        Self {
            version: view.version,
            scene: view.scene,
            frame_url: view.frame_url,
            page_url: view.page_url,
            token: view.token,
            expires_at: view.expires_at,
        }
    }
}

fn page_input(page: ArtifactPageRequest) -> Result<PageInput, ArtifactError> {
    let mut files = BTreeMap::new();
    for file in page.files {
        let source = match (file.content_base64, file.sha256) {
            (Some(content), None) => FileSource::Bytes(
                base64::engine::general_purpose::STANDARD
                    .decode(content)
                    .map_err(|_| {
                        ArtifactError::InvalidPage(format!("{} is not valid base64", file.path))
                    })?,
            ),
            (None, Some(sha256)) => FileSource::Stored { sha256 },
            _ => {
                return Err(ArtifactError::InvalidPage(format!(
                    "{} needs exactly one of contentBase64 and sha256",
                    file.path
                )));
            }
        };
        if files.insert(file.path.clone(), source).is_some() {
            return Err(ArtifactError::InvalidPage(format!(
                "{} is listed twice",
                file.path
            )));
        }
    }
    Ok(PageInput {
        files,
        scenes: page.scenes,
        runtime: page.runtime.unwrap_or_default(),
        declares: page.declares,
        message: page.message,
    })
}

/// Why a person is refused their own view of an artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactAccessErrorCode {
    /// Only the artifact's public link lets them in and they are outside its
    /// owner's organization: they get the visitor's view instead.
    LinkOnly,
}

/// A refusal of a person's own view, with a code the app acts on.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactAccessErrorResponse {
    /// What happened, in words.
    pub message: String,
    /// Which refusal.
    pub code: ArtifactAccessErrorCode,
}

/// Why a shared read is not served, for the page to tell its viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SharedReadErrorCode {
    /// Declared, and waiting for the owner's approval.
    WaitingForApproval,
    /// Neither approved nor declared.
    NotShared,
    /// The saved query's answer is more than a shared read holds.
    AnswerTooLarge,
}

/// Why a page's refresh did not run, for the page to tell its viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefreshErrorCode {
    /// Declared, and waiting for the owner's approval.
    WaitingForApproval,
    /// Neither approved nor declared.
    NotDeclared,
    /// The routine is paused.
    Paused,
    /// The routine changed since the owner approved it.
    RoutineChanged,
    /// The routine is gone or no longer the approver's.
    RoutineUnavailable,
    /// The owner's AI allowance is spent.
    AllowanceExhausted,
    /// An app the routine uses is not connected for its owner.
    AppsNotConnected,
    /// Routines are unavailable right now.
    Unavailable,
}

/// A refresh's refusal: the message, and a code a page can act on.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefreshErrorResponse {
    /// What happened, in words.
    pub message: String,
    /// Which refusal.
    pub code: RefreshErrorCode,
    /// Who must approve it, by name, while it waits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

/// A shared read's refusal: the message, and a code a page can act on.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedReadErrorResponse {
    /// What happened, in words.
    pub message: String,
    /// Which refusal.
    pub code: SharedReadErrorCode,
    /// Who must approve it, by name, while it waits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

impl IntoResponse for ArtifactError {
    fn into_response(self) -> Response {
        // The artifact's own database answers as the database's own routes
        // do, so a page's database call reads the same either way.
        let error = match self {
            Self::Database(error) => return error.into_response(),
            other => other,
        };
        match &error {
            Self::SharedReadWaiting { owner, .. } => {
                return (
                    StatusCode::CONFLICT,
                    Json(SharedReadErrorResponse {
                        message: error.to_string(),
                        code: SharedReadErrorCode::WaitingForApproval,
                        owner: owner.clone(),
                    }),
                )
                    .into_response();
            }
            Self::LinkOnly => {
                return (
                    StatusCode::FORBIDDEN,
                    Json(ArtifactAccessErrorResponse {
                        message: error.to_string(),
                        code: ArtifactAccessErrorCode::LinkOnly,
                    }),
                )
                    .into_response();
            }
            Self::SharedReadNotShared(_) => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(SharedReadErrorResponse {
                        message: error.to_string(),
                        code: SharedReadErrorCode::NotShared,
                        owner: None,
                    }),
                )
                    .into_response();
            }
            Self::SharedReadTooLarge { .. } => {
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(SharedReadErrorResponse {
                        message: error.to_string(),
                        code: SharedReadErrorCode::AnswerTooLarge,
                        owner: None,
                    }),
                )
                    .into_response();
            }
            Self::RefreshWaiting { .. }
            | Self::RefreshNotDeclared(_)
            | Self::RefreshStopped { .. }
            | Self::RefreshRefused(_) => return refresh_refusal(&error),
            _ => {}
        }
        let status = match &error {
            Self::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::NotFound
            | Self::VersionNotFound(_)
            | Self::SceneNotFound(_)
            | Self::NoDatabase
            | Self::QueryUnavailable
            | Self::SharedReadNotShared(_)
            | Self::RefreshNotDeclared(_) => StatusCode::NOT_FOUND,
            Self::InvalidPage(_)
            | Self::UnknownContent(_)
            | Self::NotYetSupported(_)
            | Self::InvalidRequest(_)
            | Self::NoTeam => StatusCode::BAD_REQUEST,
            Self::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
            Self::SharedReadTooLarge { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::StaleBase { .. }
            | Self::TooManyPins(_)
            | Self::TooManyHomeWidgets(_)
            | Self::DeclarationChanged(_)
            | Self::SharedReadWaiting { .. }
            | Self::RefreshWaiting { .. }
            | Self::RefreshStopped { .. }
            | Self::RefreshDeclarationChanged(_) => StatusCode::CONFLICT,
            Self::RefreshRefused(RunRefusal::Unavailable) => StatusCode::SERVICE_UNAVAILABLE,
            Self::RefreshRefused(_) => StatusCode::CONFLICT,
            Self::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::NoActingUser
            | Self::NotEnabled
            | Self::PersonOnly
            | Self::LinkOnly
            | Self::NotArtifactOwner
            | Self::DatabaseNotOwned
            | Self::NotGalleryOwner
            | Self::RoutineNotOwned => StatusCode::FORBIDDEN,
            Self::InvalidToken => StatusCode::UNAUTHORIZED,
            Self::Internal(error) => {
                tracing::error!(error = ?error, "artifact request failed");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        let message = match &error {
            Self::Internal(_) => "internal error".to_owned(),
            other => other.to_string(),
        };
        let mut response = (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response();
        if let Self::RateLimited {
            retry_after_seconds,
        } = &error
            && let Ok(value) = axum::http::HeaderValue::from_str(&retry_after_seconds.to_string())
        {
            response
                .headers_mut()
                .insert(axum::http::header::RETRY_AFTER, value);
        }
        response
    }
}

/// A refresh's refusal, with the code a page acts on.
fn refresh_refusal(error: &ArtifactError) -> Response {
    let (status, code, owner) = match error {
        ArtifactError::RefreshWaiting { owner, .. } => (
            StatusCode::CONFLICT,
            RefreshErrorCode::WaitingForApproval,
            owner.clone(),
        ),
        ArtifactError::RefreshStopped { stop, .. } => (
            StatusCode::CONFLICT,
            match stop {
                RefreshStop::Paused => RefreshErrorCode::Paused,
                RefreshStop::RoutineChanged => RefreshErrorCode::RoutineChanged,
                RefreshStop::RoutineUnavailable => RefreshErrorCode::RoutineUnavailable,
            },
            None,
        ),
        ArtifactError::RefreshRefused(RunRefusal::AllowanceExhausted) => (
            StatusCode::CONFLICT,
            RefreshErrorCode::AllowanceExhausted,
            None,
        ),
        ArtifactError::RefreshRefused(RunRefusal::AppsNotConnected) => (
            StatusCode::CONFLICT,
            RefreshErrorCode::AppsNotConnected,
            None,
        ),
        ArtifactError::RefreshRefused(RunRefusal::Unavailable) => (
            StatusCode::SERVICE_UNAVAILABLE,
            RefreshErrorCode::Unavailable,
            None,
        ),
        _ => (StatusCode::NOT_FOUND, RefreshErrorCode::NotDeclared, None),
    };
    (
        status,
        Json(RefreshErrorResponse {
            message: error.to_string(),
            code,
            owner,
        }),
    )
        .into_response()
}

#[derive(Deserialize)]
struct VersionPath {
    #[expect(dead_code, reason = "the document is loaded by the middleware")]
    document_id: String,
    number: VersionNumber,
}

/// Load the artifact document the path names for the access extractor;
/// anything that is not an artifact is not found here.
pub(crate) async fn load_artifact_document<D>(
    State(documents): State<Arc<D>>,
    Path(params): Path<BTreeMap<String, String>>,
    mut request: Request,
    next: Next,
) -> Response
where
    D: ArtifactDocumentContext,
{
    let Some(document_id) = params.get("document_id") else {
        return ArtifactError::NotFound.into_response();
    };
    match documents.load(document_id).await {
        Ok(Some(document)) if document.file_type.as_deref() == Some("artifact") => {
            request.extensions_mut().insert(document);
            next.run(request).await
        }
        Ok(_) => ArtifactError::NotFound.into_response(),
        Err(error) => error.into_response(),
    }
}

/// Create an artifact with its first version. Link sharing starts off.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts",
    operation_id = "create_artifact",
    request_body = CreateArtifactRequest,
    responses(
        (status = 201, body = ArtifactResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn create_artifact_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    project: ProjectBodyAccessLevelExtractorV2<EditAccessLevel, CreateArtifactRequest, Svc, Auth>,
) -> Result<(StatusCode, Json<ArtifactResponse>), ArtifactError>
where
    T: ArtifactsApi,
    D: ArtifactDocumentContext,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let request = project.into_inner();
    let artifact = state
        .service
        .create(
            &principal,
            CreateArtifact {
                name: request.name,
                project_id: request.project_id,
                page: page_input(request.page)?,
                origin_session: agent_correlation::context::current_session(),
            },
            Utc::now(),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(artifact.into())))
}

/// The artifact and the version it serves.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}",
    operation_id = "get_artifact",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 200, body = ArtifactResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn get_artifact_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<ArtifactResponse>, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let artifact = state
        .service
        .artifact(&access.entity_access_receipt)
        .await?;
    Ok(Json(artifact.into()))
}

/// The artifact's versions, newest first.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/versions",
    operation_id = "list_artifact_versions",
    params(("document_id" = String, Path, description = "The artifact document")),
    responses(
        (status = 200, body = ArtifactVersionsResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn list_versions_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<ArtifactVersionsResponse>, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let versions = state
        .service
        .versions(&access.entity_access_receipt)
        .await?;
    Ok(Json(ArtifactVersionsResponse {
        versions: versions.into_iter().map(Into::into).collect(),
    }))
}

/// Save a new version, live at once. Needs edit access.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/versions",
    operation_id = "publish_artifact_version",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = PublishArtifactVersionRequest,
    responses(
        (status = 201, body = ArtifactVersionResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, description = "The base version is not the current one", body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn publish_version_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    access: DocumentAccessExtractor<EditAccessLevel, Svc, Auth>,
    Json(request): Json<PublishArtifactVersionRequest>,
) -> Result<(StatusCode, Json<ArtifactVersionResponse>), ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let version = state
        .service
        .publish(
            &access.entity_access_receipt,
            request.base_version,
            page_input(request.page)?,
            Utc::now(),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(version.into())))
}

/// One version's file table.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/versions/{number}",
    operation_id = "get_artifact_version",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("number" = u32, Path, description = "The version number"),
    ),
    responses(
        (status = 200, body = ArtifactVersionResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn get_version_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    Path(path): Path<VersionPath>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<ArtifactVersionResponse>, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let version = state
        .service
        .version(&access.entity_access_receipt, path.number)
        .await?;
    Ok(Json(version.into()))
}

/// Every file of a version with its bytes, so an agent can read back the
/// source it will change.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/{document_id}/versions/{number}/files",
    operation_id = "get_artifact_version_files",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("number" = u32, Path, description = "The version number"),
    ),
    responses(
        (status = 200, body = ArtifactFilesResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn get_files_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    Path(path): Path<VersionPath>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<ArtifactFilesResponse>, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let files = state
        .service
        .files(&access.entity_access_receipt, path.number)
        .await?;
    Ok(Json(ArtifactFilesResponse {
        version: path.number,
        files: files.into_iter().map(Into::into).collect(),
    }))
}

/// Save an old version again as the newest. Needs edit access.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/versions/{number}/restore",
    operation_id = "restore_artifact_version",
    params(
        ("document_id" = String, Path, description = "The artifact document"),
        ("number" = u32, Path, description = "The version to restore"),
    ),
    request_body = RestoreArtifactVersionRequest,
    responses(
        (status = 201, body = ArtifactVersionResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, description = "The base version is not the current one", body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn restore_version_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    Path(path): Path<VersionPath>,
    access: DocumentAccessExtractor<EditAccessLevel, Svc, Auth>,
    Json(request): Json<RestoreArtifactVersionRequest>,
) -> Result<(StatusCode, Json<ArtifactVersionResponse>), ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let version = state
        .service
        .restore(
            &access.entity_access_receipt,
            path.number,
            request.base_version,
            request.message,
            Utc::now(),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(version.into())))
}

/// A frame URL and a content token for the caller to see a version. The
/// token lasts minutes; the frame asks again before it expires.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/view",
    operation_id = "view_artifact",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = ViewArtifactRequest,
    responses(
        (status = 200, body = ArtifactViewResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, description = "The caller opens this artifact only as a visitor on its public link (`link_only`)", body = ArtifactAccessErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
async fn view_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    Json(request): Json<ViewArtifactRequest>,
) -> Result<Json<ArtifactViewResponse>, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let view = state
        .service
        .view(
            &access.entity_access_receipt,
            request.version,
            request.scene,
            Utc::now(),
        )
        .await?;
    Ok(Json(view.into()))
}

/// Count a request against `key`, refusing it once the window's count is
/// spent. A limiter that cannot answer refuses too.
async fn spend<L: RateLimitService>(
    limiter: &L,
    key: RateLimitKey,
    config: RateLimitConfig,
) -> Result<(), ArtifactError> {
    match limiter.check_rate_limit(key, config).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(_)) => Err(ArtifactError::TooManyRequests),
        Err(report) => Err(ArtifactError::Internal(anyhow::anyhow!(
            "rate limit check failed: {report:?}"
        ))),
    }
}

/// A rate limiter a router state holds without a type parameter, for the
/// public routes outside this router (a visitor's shared reads).
pub trait PublicLimiter: Send + Sync + 'static {
    /// Count a request against `key`, refusing it once the window's count
    /// is spent.
    fn spend(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> Pin<Box<dyn Future<Output = Result<(), ArtifactError>> + Send + '_>>;
}

impl<L: RateLimitService> PublicLimiter for L {
    fn spend(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> Pin<Box<dyn Future<Output = Result<(), ArtifactError>> + Send + '_>> {
        Box::pin(spend(self, key, config))
    }
}

/// The OpenAPI description of the `/artifacts` routes.
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        create_artifact_handler,
        get_artifact_handler,
        list_versions_handler,
        publish_version_handler,
        get_version_handler,
        get_files_handler,
        restore_version_handler,
        view_handler,
        database::apply_database_ops_handler,
        public::public_view_handler,
        public::visitor_preview_handler,
        public::report_handler,
        public::get_team_settings_handler,
        public::put_team_settings_handler,
        public::list_reports_handler,
        public::review_reports_handler,
        remix::remix_artifact_handler,
    ),
    components(schemas(
        remix::RemixArtifactRequest,
        ArtifactRemixOriginResponse,
        ArtifactAccessErrorResponse,
        ArtifactAccessErrorCode,
        public::VisitorViewRequest,
        public::ArtifactVisitorViewResponse,
        public::ReportArtifactRequest,
        public::ArtifactTeamSettings,
        public::ArtifactReportResponse,
        public::ArtifactReportsResponse,
        public::ArtifactReportDecision,
        public::ReviewArtifactReportsRequest,
        crate::domain::models::DatabaseDeclaration,
        CreateArtifactRequest,
        PublishArtifactVersionRequest,
        RestoreArtifactVersionRequest,
        ViewArtifactRequest,
        ArtifactFileInput,
        ArtifactPageRequest,
        ArtifactResponse,
        ArtifactVersionResponse,
        ArtifactVersionsResponse,
        ArtifactVersionSummaryResponse,
        ArtifactPublisherResponse,
        ArtifactFilesResponse,
        ArtifactFileContentResponse,
        ArtifactViewResponse,
        StoredFile,
        Scene,
        Declares,
        crate::domain::models::PropDeclaration,
        crate::domain::models::RefreshDeclaration,
        RuntimeVersion,
    )),
    tags((name = "artifacts", description = "Agent-written HTML pages kept as versioned Macro documents"))
)]
pub struct ArtifactsApiDoc;

/// The `/artifacts` routes, to nest at `/artifacts`.
pub fn artifacts_router<T, D, Svc, Auth, L, S>(
    state: ArtifactsRouterState<T, D, Svc, Auth, L>,
) -> Router<S>
where
    T: ArtifactsApi,
    D: ArtifactDocumentContext,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
    S: Clone + Send + Sync + 'static,
{
    let document_routes = Router::new()
        .route(
            "/{document_id}",
            get(get_artifact_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/{document_id}/versions",
            get(list_versions_handler::<T, D, Svc, Auth, L>)
                .post(publish_version_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/{document_id}/versions/{number}",
            get(get_version_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/{document_id}/versions/{number}/files",
            get(get_files_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/{document_id}/versions/{number}/restore",
            post(restore_version_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/{document_id}/view",
            post(view_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/{document_id}/visitor-preview",
            post(public::visitor_preview_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/{document_id}/database/ops",
            post(database::apply_database_ops_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/{document_id}/remix",
            post(remix::remix_artifact_handler::<T, D, Svc, Auth, L>),
        )
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(&state.documents),
            load_artifact_document::<D>,
        ));

    // A public link's routes take no credential and so load no document for
    // an access check; the service answers whether the link serves.
    let public_routes = Router::new()
        .route(
            "/{document_id}/public",
            post(public::public_view_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/{document_id}/reports",
            post(public::report_handler::<T, D, Svc, Auth, L>),
        );

    let team_routes = Router::new()
        .route(
            "/team-settings",
            get(public::get_team_settings_handler::<T, D, Svc, Auth, L>)
                .put(public::put_team_settings_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/reports",
            get(public::list_reports_handler::<T, D, Svc, Auth, L>),
        )
        .route(
            "/reports/{document_id}/review",
            post(public::review_reports_handler::<T, D, Svc, Auth, L>),
        );

    Router::new()
        .route("/", post(create_artifact_handler::<T, D, Svc, Auth, L>))
        .merge(document_routes)
        .merge(public_routes)
        .merge(team_routes)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state)
}
