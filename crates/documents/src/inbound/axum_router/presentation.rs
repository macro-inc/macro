//! PowerPoint routes: read a deck as text, apply an atomic batch of edit
//! operations, or save an edited copy, through the same presentation service
//! and access checks as the ReadPresentation and EditPresentation tools.

use super::DocumentRouterState;
use crate::domain::{
    create::{NewDocumentMetadata, NonMarkdownFileType},
    models::DocumentError,
    ports::{DocumentService, create::DocumentCreationService},
    presentation::{PresentationEditOutcome, PresentationError, blank_deck},
};
use axum::{
    Extension, Json,
    extract::{Path, State, rejection::JsonRejection},
};
use axum_extra::extract::Query;
use entity_access::{
    domain::{
        models::{EditAccessLevel, EntityType, ViewAccessLevel},
        ports::EntityAccessService,
    },
    inbound::axum_extractors::{
        DocumentAccessExtractor, ProjectBodyAccessLevelExtractorV2, principal_entity_access_receipt,
    },
};
use entity_registry::CreationPrincipalExtractor;
use macro_authorization::{AnyPrincipal, MacroAuthorizationExtractor, MacroAuthorizationService};
use model::document::{DocumentBasic, FileType};
use pptx_engine::EditOp;

/// Which slides to read.
#[derive(Debug, Default, serde::Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PresentationReadQuery {
    /// 1-based slide numbers to read; omit for the whole deck.
    #[serde(default, rename = "slide")]
    #[param(style = Form, explode)]
    pub slides: Vec<u32>,
}

/// A presentation described as text.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct PresentationDescription {
    /// Slide size, layouts, theme colors, and each slide's id, layout and
    /// shapes (ids, kinds, positions and sizes in points, text, tables,
    /// charts, pictures), plus sections, masters, comments and notes.
    pub content: String,
}

/// An atomic batch of edit operations.
#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
pub struct PresentationEditRequest {
    /// Operations validated and committed together, in order: 1 to 100.
    pub operations: Vec<EditOp>,
}

/// Where an edited copy of a presentation is created.
#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PresentationCopyRequest {
    /// Name of the new presentation, without the `.pptx` extension.
    #[schema(min_length = 1)]
    pub name: String,
    /// Project to create it in; defaults to the original's project when the
    /// caller can edit it.
    #[serde(default)]
    pub project_id: Option<uuid::Uuid>,
    /// Operations to apply to the copy, at most 100; none for a plain copy.
    #[serde(default)]
    pub operations: Vec<EditOp>,
}

/// Which slides to render.
#[derive(Debug, Default, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PresentationRenderRequest {
    /// 1-based slide numbers to render, at most 8 shown; omit for the first 8.
    #[serde(default)]
    pub slides: Option<Vec<SlideNumber>>,
}

/// A 1-based slide number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(try_from = "u32")]
pub struct SlideNumber(u32);

impl utoipa::PartialSchema for SlideNumber {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::schema::ObjectBuilder::new()
            .schema_type(utoipa::openapi::schema::Type::Integer)
            .format(Some(utoipa::openapi::schema::SchemaFormat::KnownFormat(
                utoipa::openapi::schema::KnownFormat::Int32,
            )))
            .minimum(Some(1))
            .description(Some("A 1-based slide number."))
            .into()
    }
}

impl utoipa::ToSchema for SlideNumber {
    fn name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("SlideNumber")
    }
}

impl TryFrom<u32> for SlideNumber {
    type Error = &'static str;

    fn try_from(slide: u32) -> Result<Self, Self::Error> {
        if slide == 0 {
            Err("slide numbers start at 1")
        } else {
            Ok(Self(slide))
        }
    }
}

/// A stored PNG of one or more slides.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PresentationSlideImage {
    /// Static file id of the PNG; read it through
    /// `GET /documents/{document_id}/presentation/renders/{file_id}`.
    pub file_id: String,
    /// 1-based slides it shows, left to right, top to bottom, in a grid of
    /// two columns when there are several.
    pub slides: Vec<u32>,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Slides rendered as at most two PNGs, kept as the caller's files.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PresentationRendered {
    /// Slides in the deck.
    pub slide_count: u32,
    /// The images, in slide order.
    pub images: Vec<PresentationSlideImage>,
    /// Slides asked for but not rendered, over the limit of 8.
    pub omitted: Vec<u32>,
}

/// A new, empty presentation to create.
#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatePresentationRequest {
    /// Presentation name, without the `.pptx` extension.
    #[schema(min_length = 1)]
    pub document_name: String,
    /// Project to create it in; the caller needs edit access to it.
    #[serde(default)]
    pub project_id: Option<uuid::Uuid>,
}

/// A created presentation.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatePresentationResponse {
    /// The new presentation's document ID; it opens like any uploaded
    /// `.pptx`.
    pub document_id: String,
}

fn ensure_presentation(document: &DocumentBasic) -> Result<(), DocumentError> {
    if document.try_file_type() != Some(FileType::Pptx) {
        return Err(DocumentError::BadRequest(
            "the document is not a PowerPoint (.pptx) presentation".to_string(),
        ));
    }
    Ok(())
}

/// Operations the engine rejects are the caller's to fix; the rest are ours.
fn presentation_error(error: anyhow::Error) -> DocumentError {
    match error.downcast_ref::<PresentationError>() {
        Some(rejected) => DocumentError::BadRequest(rejected.to_string()),
        None => DocumentError::Internal(error),
    }
}

/// Read a PowerPoint deck as text with the caller's view access: every
/// slide's id and shapes with their ids, positions and text. Edits address
/// slides and shapes by these ids, which are not slide numbers.
#[utoipa::path(
    get,
    tag = "document",
    path = "/documents/{document_id}/presentation",
    operation_id = "read_presentation",
    params(
        ("document_id" = String, Path, description = "Document identity"),
        PresentationReadQuery
    ),
    responses(
        (status = 200, body = PresentationDescription),
        (status = 400, description = "Not a readable PowerPoint presentation", body = model_error_response::ErrorResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Document access denied"),
        (status = 404, description = "Document not found"),
        (status = 500, body = model_error_response::ErrorResponse)
    )
)]
#[tracing::instrument(skip_all, fields(document_id = %document.document_id, slides = query.slides.len()), err)]
pub async fn read_presentation_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    State(state): State<DocumentRouterState<T, Svc, Auth>>,
    // Request-local metadata from validate_document_exists_middleware, not a shared service.
    // ast-grep-ignore: rust-no-axum-extension-param
    Extension(document): Extension<DocumentBasic>,
    Query(query): Query<PresentationReadQuery>,
) -> Result<Json<PresentationDescription>, DocumentError> {
    ensure_presentation(&document)?;
    let slides: Option<Vec<usize>> = (!query.slides.is_empty())
        .then(|| query.slides.iter().map(|&slide| slide as usize).collect());
    let content = state
        .presentations
        .read(access.entity_access_receipt, slides.as_deref())
        .await
        .map_err(presentation_error)?;
    Ok(Json(PresentationDescription { content }))
}

/// Apply a batch of edit operations to a PowerPoint deck atomically with the
/// caller's edit access, saved as a new version. If any operation fails,
/// nothing is saved.
#[utoipa::path(
    post,
    tag = "document",
    path = "/documents/{document_id}/presentation/edits",
    operation_id = "edit_presentation",
    params(("document_id" = String, Path, description = "Document identity")),
    request_body = PresentationEditRequest,
    responses(
        (status = 200, body = PresentationEditOutcome),
        (status = 400, description = "Not a PowerPoint presentation, a batch outside 1 to 100 operations, or an operation the deck rejected; nothing was saved", body = model_error_response::ErrorResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Document edit access denied"),
        (status = 404, description = "Document not found"),
        (status = 500, body = model_error_response::ErrorResponse)
    )
)]
#[tracing::instrument(
    skip_all,
    fields(document_id = %document.document_id, operations = tracing::field::Empty),
    err
)]
pub async fn edit_presentation_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: DocumentAccessExtractor<EditAccessLevel, Svc, Auth>,
    State(state): State<DocumentRouterState<T, Svc, Auth>>,
    // Request-local metadata from validate_document_exists_middleware, not a shared service.
    // ast-grep-ignore: rust-no-axum-extension-param
    Extension(document): Extension<DocumentBasic>,
    body: Result<Json<PresentationEditRequest>, JsonRejection>,
) -> Result<Json<PresentationEditOutcome>, DocumentError> {
    let Json(request) =
        body.map_err(|rejection| DocumentError::BadRequest(rejection.body_text()))?;
    ensure_presentation(&document)?;
    tracing::Span::current().record("operations", request.operations.len());
    state
        .presentations
        .edit(access.entity_access_receipt, &request.operations)
        .await
        .map(Json)
        .map_err(presentation_error)
}

/// Create an edited copy of a PowerPoint deck as a new presentation, leaving
/// the original unchanged. Needs view access to the deck and edit access to
/// the destination project; the outcome's `documentId` is the copy.
#[utoipa::path(
    post,
    tag = "document",
    path = "/documents/{document_id}/presentation/copy",
    operation_id = "copy_presentation",
    params(("document_id" = String, Path, description = "Document identity")),
    request_body = PresentationCopyRequest,
    responses(
        (status = 200, body = PresentationEditOutcome),
        (status = 400, description = "Not a PowerPoint presentation, an empty name, more than 100 operations, or an operation the deck rejected; nothing was created", body = model_error_response::ErrorResponse),
        (status = 401, description = "No edit access to the destination project", body = model_error_response::ErrorResponse),
        (status = 403, description = "Document access denied, or the caller cannot create documents"),
        (status = 404, description = "Document not found"),
        (status = 422, description = "Document name exceeds the maximum length"),
        (status = 500, body = model_error_response::ErrorResponse)
    )
)]
#[tracing::instrument(
    skip_all,
    fields(document_id = %document.document_id, operations = tracing::field::Empty),
    err
)]
pub async fn copy_presentation_handler<
    T: DocumentService + DocumentCreationService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    caller: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    State(state): State<DocumentRouterState<T, Svc, Auth>>,
    // Request-local metadata from validate_document_exists_middleware, not a shared service.
    // ast-grep-ignore: rust-no-axum-extension-param
    Extension(document): Extension<DocumentBasic>,
    body: Result<Json<PresentationCopyRequest>, JsonRejection>,
) -> Result<Json<PresentationEditOutcome>, DocumentError> {
    let Json(request) =
        body.map_err(|rejection| DocumentError::BadRequest(rejection.body_text()))?;
    ensure_presentation(&document)?;
    tracing::Span::current().record("operations", request.operations.len());
    let name = request.name.trim().trim_end_matches(".pptx").trim();
    if name.is_empty() {
        return Err(DocumentError::BadRequest(
            "name must name the new presentation".to_string(),
        ));
    }

    let project_id = match request.project_id {
        Some(project_id) => {
            principal_entity_access_receipt::<EditAccessLevel>(
                state.access_service.as_ref(),
                &caller.authorization,
                &project_id.to_string(),
                EntityType::Project,
            )
            .await
            .map_err(|error| {
                tracing::info!(error = ?error, "presentation copy destination project denied");
                DocumentError::Unauthorized
            })?;
            Some(project_id)
        }
        None => original_project(&state, &caller, &document).await,
    };

    let (bytes, mut outcome) = state
        .presentations
        .edited_copy(access.entity_access_receipt, &request.operations)
        .await
        .map_err(presentation_error)?;
    let mut metadata = NewDocumentMetadata::builder(name.to_string());
    if let Some(project_id) = project_id {
        metadata = metadata.project_id(project_id);
    }
    let file_type = NonMarkdownFileType::new(FileType::Pptx)?;
    let created = state
        .creator
        .create_file(&principal, metadata.build(), file_type, bytes)
        .await?;
    outcome.document_id = created.document_id().to_string();
    Ok(Json(outcome))
}

/// The original's project, when the caller may add documents to it.
async fn original_project<T, Svc: EntityAccessService, Auth>(
    state: &DocumentRouterState<T, Svc, Auth>,
    caller: &MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    document: &DocumentBasic,
) -> Option<uuid::Uuid> {
    let project_id = document.project_id.as_deref()?;
    principal_entity_access_receipt::<EditAccessLevel>(
        state.access_service.as_ref(),
        &caller.authorization,
        project_id,
        EntityType::Project,
    )
    .await
    .ok()?;
    project_id.parse().ok()
}

/// Render slides of a PowerPoint deck as PNGs with the caller's view access,
/// with the same engine as the editor, and keep them as the caller's files.
/// One or two slides get an image each; three to eight share sheets of up to
/// four in two columns.
#[utoipa::path(
    post,
    tag = "document",
    path = "/documents/{document_id}/presentation/render",
    operation_id = "render_presentation",
    params(("document_id" = String, Path, description = "Document identity")),
    request_body = PresentationRenderRequest,
    responses(
        (status = 200, body = PresentationRendered),
        (status = 400, description = "Not a readable PowerPoint presentation, or a slide outside the deck", body = model_error_response::ErrorResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Document access denied"),
        (status = 404, description = "Document not found"),
        (status = 500, body = model_error_response::ErrorResponse)
    )
)]
#[tracing::instrument(skip_all, fields(document_id = %document.document_id), err)]
pub async fn render_presentation_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    State(state): State<DocumentRouterState<T, Svc, Auth>>,
    // Request-local metadata from validate_document_exists_middleware, not a shared service.
    // ast-grep-ignore: rust-no-axum-extension-param
    Extension(document): Extension<DocumentBasic>,
    body: Result<Json<PresentationRenderRequest>, JsonRejection>,
) -> Result<Json<PresentationRendered>, DocumentError> {
    let Json(request) =
        body.map_err(|rejection| DocumentError::BadRequest(rejection.body_text()))?;
    ensure_presentation(&document)?;
    let receipt = access.entity_access_receipt;
    let owner = receipt
        .acting_user_id()
        .cloned()
        .ok_or(DocumentError::Unauthorized)?;
    let slides: Option<Vec<usize>> = request.slides.map(|slides| {
        slides
            .into_iter()
            .map(|SlideNumber(slide)| slide as usize)
            .collect()
    });
    let rendered = state
        .presentations
        .render(receipt, &owner, slides.as_deref())
        .await
        .map_err(presentation_error)?;
    Ok(Json(PresentationRendered {
        slide_count: rendered.slide_count,
        images: rendered
            .images
            .into_iter()
            .map(|image| PresentationSlideImage {
                file_id: image.file_id,
                slides: image.slides,
                width: image.width,
                height: image.height,
            })
            .collect(),
        omitted: rendered.omitted,
    }))
}

/// Every read of a render passes the view check: never served from a cache.
const RENDER_CACHE_CONTROL: &str = "private, no-store";

/// The bytes of a stored PNG render.
#[derive(utoipa::ToSchema)]
#[schema(value_type = String, format = Binary)]
pub struct PresentationRenderPng(
    /// PNG bytes.
    pub Vec<u8>,
);

/// Read a PNG rendered from this deck (by RenderPresentation, EditPresentation
/// or the render route) with the caller's view access to the deck.
#[utoipa::path(
    get,
    tag = "document",
    path = "/documents/{document_id}/presentation/renders/{file_id}",
    operation_id = "get_presentation_render",
    params(
        ("document_id" = String, Path, description = "Document identity"),
        ("file_id" = String, Path, description = "Static file id of the render")
    ),
    responses(
        (status = 200, description = "The PNG", content_type = "image/png", body = PresentationRenderPng),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Document access denied"),
        (status = 404, description = "No such document, or no render of it with this id"),
        (status = 500, body = model_error_response::ErrorResponse)
    )
)]
#[tracing::instrument(skip_all, fields(document_id = %document.document_id, file_id = %path.1), err)]
pub async fn get_presentation_render_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    State(state): State<DocumentRouterState<T, Svc, Auth>>,
    // Request-local metadata from validate_document_exists_middleware, not a shared service.
    // ast-grep-ignore: rust-no-axum-extension-param
    Extension(document): Extension<DocumentBasic>,
    Path(path): Path<(String, String)>,
) -> Result<axum::response::Response, DocumentError> {
    use axum::response::IntoResponse as _;
    let (_, file_id) = path;
    ensure_presentation(&document)?;
    let png = state
        .presentations
        .rendered_image(access.entity_access_receipt, &file_id)
        .await
        .map_err(DocumentError::Internal)?
        .ok_or_else(|| {
            DocumentError::NotFound("no such render of this presentation".to_string())
        })?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "image/png"),
            (axum::http::header::CACHE_CONTROL, RENDER_CACHE_CONTROL),
            (axum::http::header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        png,
    )
        .into_response())
}

/// Create a new, empty PowerPoint presentation: 16:9, the Office theme, the
/// standard eleven layouts and one empty Title Slide, stored as an ordinary
/// `.pptx` the caller owns.
#[utoipa::path(
    post,
    tag = "document",
    path = "/documents/create_presentation",
    operation_id = "create_presentation",
    request_body = CreatePresentationRequest,
    responses(
        (status = 200, body = CreatePresentationResponse),
        (status = 400, description = "An empty name", body = model_error_response::ErrorResponse),
        (status = 401, description = "Authentication required", body = model_error_response::ErrorResponse),
        (status = 403, description = "Project edit access denied, or the caller cannot create documents"),
        (status = 422, description = "Document name exceeds the maximum length"),
        (status = 500, body = model_error_response::ErrorResponse)
    )
)]
#[tracing::instrument(skip_all, err)]
pub async fn create_presentation_handler<
    T: DocumentService + DocumentCreationService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    project: ProjectBodyAccessLevelExtractorV2<
        models_permissions::share_permission::access_level::EditAccessLevel,
        CreatePresentationRequest,
        Svc,
        Auth,
    >,
) -> Result<Json<CreatePresentationResponse>, DocumentError> {
    let request = project.into_inner();
    let name = request
        .document_name
        .trim()
        .trim_end_matches(".pptx")
        .trim();
    if name.is_empty() {
        return Err(DocumentError::BadRequest(
            "documentName must name the new presentation".to_string(),
        ));
    }
    let mut metadata = NewDocumentMetadata::builder(name.to_string());
    if let Some(project_id) = request.project_id {
        metadata = metadata.project_id(project_id);
    }
    let created = state
        .creator
        .create_file(
            &principal,
            metadata.build(),
            NonMarkdownFileType::new(FileType::Pptx)?,
            blank_deck()?,
        )
        .await?;
    Ok(Json(CreatePresentationResponse {
        document_id: created.document_id().to_string(),
    }))
}
