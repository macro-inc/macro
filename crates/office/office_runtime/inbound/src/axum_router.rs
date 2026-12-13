//! Axum router and OpenAPI annotations for the unified Office runtime endpoints mounted
//! under `/documents`.

use std::future::Future;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, FromRef, Path, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderValue,
};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use documents_core::content::DocumentContentLocation;
use documents_core::models::DocumentError;
use documents_core::permission_token::encode_receipt_permission_token;
use documents_core::ports::DocumentService;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::{
    DocumentAccessExtractor, MissingDocument, missing_document,
};
use entity_basic_types::DocumentBasic;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::MacroAuthorizationState;
use model_error_response::ErrorResponse;
use office_runtime_core::{
    OfficeEditOp, OfficeFormat, OfficeProjection, OfficeRuntimeError, OfficeRuntimeService,
    UpgradeOutcome,
};
use opc_core::ContentType;
use permissions_types::share_permission::access_level::{
    AccessLevel, EditAccessLevel, ViewAccessLevel,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::OfficeRuntimeRejection;
use crate::media_policy::{
    ASSET_CACHE_CONTROL, ASSET_CONTENT_SECURITY_POLICY, ASSET_NOSNIFF,
    resolve_asset_response_policy,
};

/// Extra JSON envelope headroom added on top of `max_asset_bytes` for `POST /office/edits`
/// requests that include base64-encoded media uploads.
const EDIT_ENVELOPE_OVERHEAD_BYTES: usize = 4 * 1024 * 1024;

/// Binary schema marker for OpenAPI raw-byte upload/download bodies.
#[derive(Debug)]
pub struct OfficeAssetBytes;

impl utoipa::PartialSchema for OfficeAssetBytes {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::schema::{KnownFormat, ObjectBuilder, SchemaFormat, Type};
        ObjectBuilder::new()
            .schema_type(Type::String)
            .format(Some(SchemaFormat::KnownFormat(KnownFormat::Binary)))
            .into()
    }
}

impl utoipa::ToSchema for OfficeAssetBytes {}

/// Minimal lookup port used by `ensure_document_exists` to populate [`DocumentBasic`] into
/// request extensions before `DocumentAccessExtractor` runs.
pub trait OfficeDocumentLookup: Send + Sync {
    /// Loads basic metadata for `document_id`, returning `Ok(None)` when the document does not
    /// exist.
    fn get_basic_document(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<DocumentBasic>, DocumentError>> + Send;
}

/// Adapter implementing [`OfficeDocumentLookup`] over any [`DocumentService`].
#[derive(Clone)]
pub struct DocumentServiceLookup<T>(pub Arc<T>);

impl<T: DocumentService> OfficeDocumentLookup for DocumentServiceLookup<T> {
    async fn get_basic_document(
        &self,
        document_id: &str,
    ) -> Result<Option<DocumentBasic>, DocumentError> {
        match self.0.internal_get_basic_document(document_id).await {
            Ok(doc) => Ok(Some(doc)),
            Err(DocumentError::NotFound(_)) => Ok(None),
            Err(err) => Err(err),
        }
    }
}

/// Shared router state for `office_runtime_inbound`.
pub struct OfficeRuntimeRouterState<Rt, D, Svc, Auth> {
    /// Unified Office runtime domain service.
    pub runtime: Arc<Rt>,
    /// Document lookup service used strictly by `ensure_document_exists` middleware.
    pub documents: Arc<D>,
    /// Entity access service for minting `EntityAccessReceipt<T>`.
    pub access_service: Arc<Svc>,
    /// Request authentication state.
    pub authorization_state: MacroAuthorizationState<Auth>,
    /// HMAC secret for minting scoped `DocumentPermissionToken` JWTs on edit routes.
    pub sync_service_jwt_secret: Arc<String>,
}

impl<Rt, D, Svc, Auth> Clone for OfficeRuntimeRouterState<Rt, D, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            runtime: Arc::clone(&self.runtime),
            documents: Arc::clone(&self.documents),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
            sync_service_jwt_secret: Arc::clone(&self.sync_service_jwt_secret),
        }
    }
}

impl<Rt, D, Svc, Auth> FromRef<OfficeRuntimeRouterState<Rt, D, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &OfficeRuntimeRouterState<Rt, D, Svc, Auth>) -> Self {
        Arc::clone(&state.access_service)
    }
}

impl<Rt, D, Svc, Auth> FromRef<OfficeRuntimeRouterState<Rt, D, Svc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &OfficeRuntimeRouterState<Rt, D, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Wire format identifier for Office documents, preserving `.xlsm` alongside `.xlsx`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OfficeDocumentFormatDto {
    /// WordprocessingML (`.docx`).
    Docx,
    /// PresentationML (`.pptx`).
    Pptx,
    /// SpreadsheetML (`.xlsx`).
    Xlsx,
    /// Macro-enabled SpreadsheetML (`.xlsm`).
    Xlsm,
}

impl OfficeDocumentFormatDto {
    /// Maps an [`OfficeFormat`] and preserved extension into the wire DTO enum.
    pub fn from_format_and_extension(format: OfficeFormat, extension: &str) -> Self {
        match format {
            OfficeFormat::Word => Self::Docx,
            OfficeFormat::Slides => Self::Pptx,
            OfficeFormat::Sheets => {
                if extension.eq_ignore_ascii_case("xlsm") {
                    Self::Xlsm
                } else {
                    Self::Xlsx
                }
            }
        }
    }
}

/// Wire outcome enum returned by `POST /documents/{document_id}/office/open`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OfficeOpenOutcomeDto {
    /// Collaborative room already existed and metadata already pointed to `sync_service`.
    AlreadySynced,
    /// Collaborative room already existed and metadata was reconciled to `sync_service`.
    MetadataReconciled,
    /// Immutable v0 archive was upgraded into a fresh Loro room and metadata updated.
    Upgraded,
}

/// Response body for `POST /documents/{document_id}/office/open`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OpenOfficeDocumentResponse {
    /// Upgrade outcome for this open call.
    pub outcome: OfficeOpenOutcomeDto,
    /// Office document format (preserving `xlsm` for macro-enabled workbooks).
    pub format: OfficeDocumentFormatDto,
    /// Canonical content location after open (`sync_service`).
    pub content_location: DocumentContentLocation,
    /// Number of unique binary asset blobs staged during an `upgraded` transition.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub staged_assets: Option<usize>,
}

/// Response body for `GET /documents/{document_id}/office/projection`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OfficeProjectionResponse {
    /// Format engine that produced `projection`.
    pub format: OfficeDocumentFormatDto,
    /// Structured format projection (`WordProjection`, `DeckProjection`, or `WorkbookProjection`).
    #[schema(value_type = Object)]
    pub projection: serde_json::Value,
}

/// Optional pre-staged binary media payload sent alongside an Office edit operation.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OfficeEditMediaUpload {
    /// Optional OPC part path hint (for example `/word/media/image1.png`).
    #[serde(default)]
    pub part_path: Option<String>,
    /// Validated MIME content type for the binary payload.
    pub content_type: String,
    /// Base64-encoded raw binary bytes.
    pub data_base64: String,
}

/// Request body for `POST /documents/{document_id}/office/edits`.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOfficeEditRequest {
    /// Tagged [`OfficeEditOp`] JSON object (`{"format":"word"|"slides"|"sheets","op":{...}}`).
    #[schema(value_type = Object)]
    pub operation: serde_json::Value,
    /// Optional binary assets to pre-stage under the document before entering the CAS retry loop.
    #[serde(default)]
    pub media_uploads: Vec<OfficeEditMediaUpload>,
}

/// Response body for `POST /documents/{document_id}/office/edits`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOfficeEditResponse {
    /// Office document format.
    pub format: OfficeDocumentFormatDto,
    /// OPC part paths touched by the edit operation.
    pub touched_parts: Vec<String>,
    /// Engine version summary after the edit.
    pub version_summary: String,
    /// Base64-encoded Loro version vector returned by `sync_service`.
    pub revision_base64: String,
}

/// Response body for `POST /documents/{document_id}/office/assets`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UploadOfficeAssetResponse {
    /// Deterministic content-addressed blob reference (`doc:<sha256>`).
    pub blob_ref: String,
    /// Verified 64-character lowercase hexadecimal SHA-256 digest.
    pub sha256: String,
    /// Stored validated MIME content type.
    pub content_type: String,
    /// Exact payload length in bytes.
    pub byte_len: u64,
}

#[derive(Deserialize)]
struct DocumentIdPath {
    document_id: String,
}

/// Path parameters for `GET /documents/{document_id}/office/assets/{blob_id}`.
#[derive(Deserialize)]
pub struct AssetBlobPath {
    /// Document identifier (validated by `ensure_document_exists` and `DocumentAccessExtractor`).
    #[allow(dead_code)]
    pub document_id: String,
    /// 64-character lowercase hexadecimal SHA-256 asset digest.
    pub blob_id: String,
}

/// Builds the Axum router for the unified Office runtime endpoints (mounted under `/documents`).
pub fn office_runtime_router<Rt, D, Svc, Auth, S>(
    state: OfficeRuntimeRouterState<Rt, D, Svc, Auth>,
) -> Router<S>
where
    Rt: OfficeRuntimeService + 'static,
    D: OfficeDocumentLookup + 'static,
    Svc: EntityAccessService + 'static,
    Auth: MacroAuthorizationService + 'static,
    S: Send + Sync + 'static,
{
    let max_asset_bytes = state.runtime.max_asset_bytes();
    let max_edit_body_bytes = max_asset_bytes
        .saturating_mul(4)
        .div_ceil(3)
        .saturating_add(EDIT_ENVELOPE_OVERHEAD_BYTES);

    Router::new()
        .route(
            "/{document_id}/office/open",
            post(open_office_document_handler::<Rt, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/office/projection",
            get(get_office_projection_handler::<Rt, D, Svc, Auth>),
        )
        .route(
            "/{document_id}/office/edits",
            post(apply_office_edit_handler::<Rt, D, Svc, Auth>)
                .layer(DefaultBodyLimit::max(max_edit_body_bytes)),
        )
        .route(
            "/{document_id}/office/assets",
            post(upload_office_asset_handler::<Rt, D, Svc, Auth>)
                .layer(DefaultBodyLimit::max(max_asset_bytes)),
        )
        .route(
            "/{document_id}/office/assets/{blob_id}",
            get(get_office_asset_handler::<Rt, D, Svc, Auth>),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            ensure_document_exists::<Rt, D, Svc, Auth>,
        ))
        .with_state(state)
}

/// Opens an Office document (`.docx`, `.pptx`, `.xlsx`, `.xlsm`), lazily upgrading legacy v0
/// S3 archives into a live Loro room while preserving the immutable v0 archive untouched.
#[utoipa::path(
    post,
    tag = "document",
    path = "/documents/{document_id}/office/open",
    operation_id = "open_office_document",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    responses(
        (status = 200, body = OpenOfficeDocumentResponse),
        (status = 400, description = "Document is not a supported Office file type", body = ErrorResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Document view access denied"),
        (status = 404, description = "Document or legacy archive not found", body = ErrorResponse),
        (status = 409, description = "Legacy archive is still pending or runtime is busy; retry shortly", body = ErrorResponse),
        (status = 422, description = "Legacy archive permanently failed preparation", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, fields(document_id = %access.entity_access_receipt.entity().entity_id))]
pub async fn open_office_document_handler<
    Rt: OfficeRuntimeService,
    D: OfficeDocumentLookup,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    State(state): State<OfficeRuntimeRouterState<Rt, D, Svc, Auth>>,
) -> Result<Json<OpenOfficeDocumentResponse>, OfficeRuntimeRejection> {
    let opened = state
        .runtime
        .open_office_document(&access.entity_access_receipt)
        .await?;

    let (outcome, staged_assets) = match opened.outcome {
        UpgradeOutcome::AlreadySynced => (OfficeOpenOutcomeDto::AlreadySynced, None),
        UpgradeOutcome::MetadataReconciled => (OfficeOpenOutcomeDto::MetadataReconciled, None),
        UpgradeOutcome::Upgraded { staged_assets, .. } => {
            (OfficeOpenOutcomeDto::Upgraded, Some(staged_assets))
        }
    };

    Ok(Json(OpenOfficeDocumentResponse {
        outcome,
        format: OfficeDocumentFormatDto::from_format_and_extension(opened.format, opened.extension),
        content_location: opened.content_location,
        staged_assets,
    }))
}

/// Returns the deterministic structured projection of a live Office document.
#[utoipa::path(
    get,
    tag = "document",
    path = "/documents/{document_id}/office/projection",
    operation_id = "get_office_projection",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    responses(
        (status = 200, body = OfficeProjectionResponse),
        (status = 400, description = "Document is not a supported Office file type", body = ErrorResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Document view access denied"),
        (status = 404, description = "Document or legacy archive not found", body = ErrorResponse),
        (status = 409, description = "Legacy archive pending or runtime busy; retry shortly", body = ErrorResponse),
        (status = 413, description = "Room state exceeds size limit", body = ErrorResponse),
        (status = 422, description = "Legacy archive permanently failed preparation", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, fields(document_id = %access.entity_access_receipt.entity().entity_id))]
pub async fn get_office_projection_handler<
    Rt: OfficeRuntimeService,
    D: OfficeDocumentLookup,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    State(state): State<OfficeRuntimeRouterState<Rt, D, Svc, Auth>>,
) -> Result<Json<OfficeProjectionResponse>, OfficeRuntimeRejection> {
    let projected = state
        .runtime
        .project_office_document(&access.entity_access_receipt)
        .await?;

    let format =
        OfficeDocumentFormatDto::from_format_and_extension(projected.format, projected.extension);
    let value = match projected.projection {
        OfficeProjection::Word(word) => serde_json::to_value(word).map_err(|err| {
            OfficeRuntimeError::Backend(format!("failed to serialize word projection: {err}"))
        })?,
        OfficeProjection::Slides(deck) => serde_json::to_value(deck).map_err(|err| {
            OfficeRuntimeError::Backend(format!("failed to serialize slides projection: {err}"))
        })?,
        OfficeProjection::Sheets(workbook) => serde_json::to_value(workbook).map_err(|err| {
            OfficeRuntimeError::Backend(format!("failed to serialize sheets projection: {err}"))
        })?,
    };

    Ok(Json(OfficeProjectionResponse {
        format,
        projection: value,
    }))
}

/// Applies an atomic CRDT edit operation to a live Office document with bounded optimistic
/// concurrency retries and pre-staged binary media uploads.
#[utoipa::path(
    post,
    tag = "document",
    path = "/documents/{document_id}/office/edits",
    operation_id = "apply_office_edit",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    request_body = ApplyOfficeEditRequest,
    responses(
        (status = 200, body = ApplyOfficeEditResponse),
        (status = 400, description = "Invalid edit operation or unsupported file type", body = ErrorResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Document edit access denied"),
        (status = 404, description = "Document or legacy archive not found", body = ErrorResponse),
        (status = 409, description = "Concurrent edit conflict or pending upgrade; retry shortly", body = ErrorResponse),
        (status = 413, description = "Room state or media upload exceeds size limit", body = ErrorResponse),
        (status = 422, description = "Legacy archive permanently failed preparation", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, fields(document_id = %access.entity_access_receipt.entity().entity_id))]
pub async fn apply_office_edit_handler<
    Rt: OfficeRuntimeService,
    D: OfficeDocumentLookup,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: DocumentAccessExtractor<EditAccessLevel, Svc, Auth>,
    State(state): State<OfficeRuntimeRouterState<Rt, D, Svc, Auth>>,
    Json(req): Json<ApplyOfficeEditRequest>,
) -> Result<Json<ApplyOfficeEditResponse>, OfficeRuntimeRejection> {
    let op: OfficeEditOp = serde_json::from_value(req.operation).map_err(|err| {
        OfficeRuntimeError::InvalidRequest(format!("invalid office edit operation: {err}"))
    })?;

    let mut media_uploads = Vec::with_capacity(req.media_uploads.len());
    for upload in req.media_uploads {
        let content_type = ContentType::parse(upload.content_type.trim()).map_err(|err| {
            OfficeRuntimeError::InvalidAsset(format!("invalid media upload Content-Type: {err}"))
        })?;
        let bytes = BASE64_STANDARD
            .decode(upload.data_base64.as_bytes())
            .map_err(|err| {
                OfficeRuntimeError::InvalidAsset(format!("invalid media upload base64: {err}"))
            })?;
        media_uploads.push((upload.part_path, content_type, bytes));
    }

    let token = encode_receipt_permission_token(
        &access.entity_access_receipt,
        AccessLevel::Edit,
        &state.sync_service_jwt_secret,
    )
    .map_err(|err| match err {
        DocumentError::Unauthorized => OfficeRuntimeError::Unauthorized,
        other => OfficeRuntimeError::Backend(format!("failed to mint permission token: {other}")),
    })?;

    let applied = state
        .runtime
        .apply_office_edit(&access.entity_access_receipt, &token, &op, &media_uploads)
        .await?;

    Ok(Json(ApplyOfficeEditResponse {
        format: OfficeDocumentFormatDto::from_format_and_extension(
            applied.format,
            applied.extension,
        ),
        touched_parts: applied
            .summary
            .touched_parts
            .into_iter()
            .map(|part| part.as_str().to_owned())
            .collect(),
        version_summary: applied.summary.version,
        revision_base64: BASE64_STANDARD.encode(&applied.revision),
    }))
}

/// Fetches a private document-scoped Office binary asset by its 64-character lowercase hex
/// SHA-256 digest, enforcing document view access and strict XSS-hardened response headers.
#[utoipa::path(
    get,
    tag = "document",
    path = "/documents/{document_id}/office/assets/{blob_id}",
    operation_id = "get_office_asset",
    params(
        ("document_id" = String, Path, description = "Document ID"),
        ("blob_id" = String, Path, description = "64-character lowercase hex SHA-256 asset digest")
    ),
    responses(
        (status = 200, description = "Verified document-scoped Office asset bytes", body = inline(OfficeAssetBytes), content_type = "application/octet-stream"),
        (status = 400, description = "Invalid blob_id or unsupported document file type", body = ErrorResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Document view access denied"),
        (status = 404, description = "Document or asset not found", body = ErrorResponse),
        (status = 413, description = "Asset exceeds maximum allowed size", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, fields(document_id = %access.entity_access_receipt.entity().entity_id))]
pub async fn get_office_asset_handler<
    Rt: OfficeRuntimeService,
    D: OfficeDocumentLookup,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    State(state): State<OfficeRuntimeRouterState<Rt, D, Svc, Auth>>,
    Path(AssetBlobPath { blob_id, .. }): Path<AssetBlobPath>,
) -> Result<Response, OfficeRuntimeRejection> {
    let verified = state
        .runtime
        .get_office_asset(&access.entity_access_receipt, &blob_id)
        .await?;

    let policy = resolve_asset_response_policy(&verified.content_type);
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(policy.content_type));
    headers.insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_static(policy.content_disposition),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(ASSET_CACHE_CONTROL));
    headers.insert(
        axum::http::header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static(ASSET_NOSNIFF),
    );
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(ASSET_CONTENT_SECURITY_POLICY),
    );

    Ok((StatusCode::OK, headers, verified.bytes).into_response())
}

/// Uploads a binary asset scoped privately to an Office document under
/// `office-assets/{document_id}/{sha256}` and returns its deterministic `doc:<sha256>`
/// reference and digest metadata.
#[utoipa::path(
    post,
    tag = "document",
    path = "/documents/{document_id}/office/assets",
    operation_id = "upload_office_asset",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    request_body(content = inline(OfficeAssetBytes), content_type = "application/octet-stream", description = "Raw binary asset bytes (up to 50 MiB)"),
    responses(
        (status = 200, body = UploadOfficeAssetResponse),
        (status = 400, description = "Empty payload, invalid Content-Type, or unsupported document file type", body = ErrorResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Document edit access denied"),
        (status = 404, description = "Document not found", body = ErrorResponse),
        (status = 413, description = "Asset exceeds maximum allowed size", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all, fields(document_id = %access.entity_access_receipt.entity().entity_id, byte_len = body.len()))]
pub async fn upload_office_asset_handler<
    Rt: OfficeRuntimeService,
    D: OfficeDocumentLookup,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: DocumentAccessExtractor<EditAccessLevel, Svc, Auth>,
    State(state): State<OfficeRuntimeRouterState<Rt, D, Svc, Auth>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<UploadOfficeAssetResponse>, OfficeRuntimeRejection> {
    let content_type = headers
        .get(CONTENT_TYPE)
        .ok_or_else(|| {
            OfficeRuntimeError::InvalidAsset("Content-Type header is required".to_owned())
        })?
        .to_str()
        .map_err(|_| {
            OfficeRuntimeError::InvalidAsset("Content-Type header must be valid UTF-8".to_owned())
        })?;

    let descriptor = state
        .runtime
        .put_office_asset(&access.entity_access_receipt, content_type, body.to_vec())
        .await?;

    Ok(Json(UploadOfficeAssetResponse {
        blob_ref: descriptor.blob_ref.as_str().to_owned(),
        sha256: descriptor.sha256.as_str().to_owned(),
        content_type: descriptor.content_type.as_str().to_owned(),
        byte_len: descriptor.byte_len,
    }))
}

/// Loads `DocumentBasic` into request extensions for `DocumentAccessExtractor` while refusing
/// to disclose whether a missing document ID exists to non-internal callers.
#[tracing::instrument(skip(state, request, next))]
async fn ensure_document_exists<
    Rt: OfficeRuntimeService + 'static,
    D: OfficeDocumentLookup + 'static,
    Svc: EntityAccessService + 'static,
    Auth: MacroAuthorizationService + 'static,
>(
    State(state): State<OfficeRuntimeRouterState<Rt, D, Svc, Auth>>,
    Path(DocumentIdPath { document_id }): Path<DocumentIdPath>,
    mut request: Request<Body>,
    next: Next,
) -> impl IntoResponse {
    let document_basic = match state.documents.get_basic_document(&document_id).await {
        Ok(Some(doc)) => doc,
        Ok(None) => {
            let (mut parts, _) = request.into_parts();
            return match missing_document::<_, Svc, Auth>(&mut parts, &state, &document_id).await {
                MissingDocument::Reject(rejection) => rejection.into_response(),
                MissingDocument::RevealToInternal => (
                    StatusCode::NOT_FOUND,
                    Json(ErrorResponse {
                        message: format!("document with id \"{document_id}\" was not found").into(),
                    }),
                )
                    .into_response(),
            };
        }
        Err(err) => {
            tracing::error!(error = ?err, document_id = %document_id, "unable to check if document exists");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "unknown error occurred".into(),
                }),
            )
                .into_response();
        }
    };

    request.extensions_mut().insert(document_basic);
    next.run(request).await.into_response()
}

/// OpenAPI fragment for the unified Office runtime endpoints, merged into `document_storage_service`'s
/// OpenAPI specification.
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        open_office_document_handler,
        get_office_projection_handler,
        apply_office_edit_handler,
        get_office_asset_handler,
        upload_office_asset_handler,
    ),
    components(schemas(
        OfficeDocumentFormatDto,
        OfficeOpenOutcomeDto,
        OpenOfficeDocumentResponse,
        OfficeProjectionResponse,
        OfficeEditMediaUpload,
        ApplyOfficeEditRequest,
        ApplyOfficeEditResponse,
        UploadOfficeAssetResponse,
        DocumentContentLocation,
    ))
)]
pub struct OfficeRuntimeApiDoc;

#[cfg(test)]
mod test;
