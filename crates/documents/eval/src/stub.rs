//! The storage service as Code Mode programs see it, for presentations only:
//! the document service's presentation routes, with their request and
//! response types, over the eval's in-memory decks. Every caller is the deck's
//! owner; anything else answers 404.

use crate::host::EvalHost;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_extra::extract::Query;
use documents::domain::presentation::{PresentationError, blank_deck};
use documents::inbound::axum_router::presentation::{
    CreatePresentationRequest, CreatePresentationResponse, PresentationCopyRequest,
    PresentationDescription, PresentationEditRequest, PresentationEdited, PresentationReadQuery,
    PresentationRendered, PresentationSlideImage,
};
use entity_access::domain::models::{EditAccessLevel, ViewAccessLevel};
use std::net::SocketAddr;

/// An error as the storage service answers it.
struct Failure(StatusCode, String);

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "message": self.1 }))).into_response()
    }
}

/// The status the document router gives a presentation error.
impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        let status = match error.downcast_ref::<PresentationError>() {
            Some(PresentationError::Busy | PresentationError::Changed { .. }) => {
                StatusCode::CONFLICT
            }
            Some(_) => StatusCode::BAD_REQUEST,
            None => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self(status, format!("{error:#}"))
    }
}

type Answer<T> = Result<Json<T>, Failure>;

/// Serves the routes on a free loopback port until the runtime stops;
/// returns the address.
pub async fn serve(host: EvalHost) -> anyhow::Result<SocketAddr> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let app = Router::new()
        .route("/documents/{id}/presentation", get(describe))
        .route("/documents/{id}/presentation/structure", get(structure))
        .route("/documents/{id}/presentation/edits", post(edit))
        .route("/documents/{id}/presentation/render", post(render))
        .route("/documents/{id}/presentation/copy", post(copy))
        .route("/documents/create_presentation", post(create))
        .fallback(|| async { Failure(StatusCode::NOT_FOUND, "not found".to_owned()) })
        .with_state(host);
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            tracing::error!(error = ?error, "presentation eval stub stopped");
        }
    });
    Ok(addr)
}

fn slides(query: &PresentationReadQuery) -> Option<Vec<usize>> {
    (!query.slides.is_empty()).then(|| query.slides.iter().map(|&n| n as usize).collect())
}

async fn describe(
    State(host): State<EvalHost>,
    Path(id): Path<String>,
    Query(query): Query<PresentationReadQuery>,
) -> Answer<PresentationDescription> {
    let content = host
        .presentations
        .read(
            EvalHost::receipt::<ViewAccessLevel>(&id)?,
            slides(&query).as_deref(),
        )
        .await?;
    Ok(Json(PresentationDescription { content }))
}

async fn structure(
    State(host): State<EvalHost>,
    Path(id): Path<String>,
    Query(query): Query<PresentationReadQuery>,
) -> Answer<documents::domain::presentation::PresentationStructure> {
    Ok(Json(
        host.presentations
            .structure(
                EvalHost::receipt::<ViewAccessLevel>(&id)?,
                slides(&query).as_deref(),
            )
            .await?,
    ))
}

async fn edit(
    State(host): State<EvalHost>,
    Path(id): Path<String>,
    Json(request): Json<PresentationEditRequest>,
) -> Answer<PresentationEdited> {
    let (outcome, version) = host
        .presentations
        .edit_versioned(
            EvalHost::receipt::<EditAccessLevel>(&id)?,
            &request.operations,
            request.expected_version,
        )
        .await?;
    Ok(Json(PresentationEdited { outcome, version }))
}

/// `PresentationRenderRequest` with plain numbers; the presentation service
/// checks them.
#[derive(serde::Deserialize)]
struct RenderRequest {
    #[serde(default)]
    slides: Option<Vec<usize>>,
}

async fn render(
    State(host): State<EvalHost>,
    Path(id): Path<String>,
    Json(request): Json<RenderRequest>,
) -> Answer<PresentationRendered> {
    let rendered = host
        .presentations
        .render(
            EvalHost::receipt::<ViewAccessLevel>(&id)?,
            &EvalHost::user(),
            request.slides.as_deref(),
        )
        .await?;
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

async fn copy(
    State(host): State<EvalHost>,
    Path(id): Path<String>,
    Json(request): Json<PresentationCopyRequest>,
) -> Answer<documents::domain::presentation::PresentationEditOutcome> {
    let (bytes, mut outcome) = host
        .presentations
        .edited_copy(
            EvalHost::receipt::<ViewAccessLevel>(&id)?,
            &request.operations,
        )
        .await?;
    outcome.document_id = host.store_new(bytes)?;
    Ok(Json(outcome))
}

async fn create(
    State(host): State<EvalHost>,
    Json(_request): Json<CreatePresentationRequest>,
) -> Answer<CreatePresentationResponse> {
    let document_id = host.store_new(blank_deck()?)?;
    Ok(Json(CreatePresentationResponse { document_id }))
}
