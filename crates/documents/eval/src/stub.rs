//! The storage service as Code Mode programs see it, for presentations only:
//! the document service's presentation routes, with their request and
//! response types and error statuses, over the eval's in-memory decks. Every
//! caller is the deck's owner; an unknown deck or route answers 404.

use crate::host::EvalHost;
use axum::extract::rejection::JsonRejection;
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
    PresentationRenderRequest, PresentationRendered, PresentationSlideImage,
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

/// The status and message the document router gives a presentation error
/// (`DocumentError`'s `conflict: …` and `bad request: …`).
impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        match error.downcast_ref::<PresentationError>() {
            Some(conflict @ (PresentationError::Busy | PresentationError::Changed { .. })) => {
                Self(StatusCode::CONFLICT, format!("conflict: {conflict}"))
            }
            Some(rejected) => Self(StatusCode::BAD_REQUEST, format!("bad request: {rejected}")),
            None => Self(StatusCode::INTERNAL_SERVER_ERROR, format!("{error:#}")),
        }
    }
}

/// A body that doesn't parse, as the router answers it.
impl From<JsonRejection> for Failure {
    fn from(rejection: JsonRejection) -> Self {
        Self(
            StatusCode::BAD_REQUEST,
            format!("bad request: {}", rejection.body_text()),
        )
    }
}

type Answer<T> = Result<Json<T>, Failure>;

/// 404 for a deck the eval doesn't hold, as the router's existence check.
fn known(host: &EvalHost, id: &str) -> Result<(), Failure> {
    host.files
        .latest(id)
        .map(|_| ())
        .ok_or_else(|| Failure(StatusCode::NOT_FOUND, format!("document not found: {id}")))
}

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
    known(&host, &id)?;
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
    known(&host, &id)?;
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
    body: Result<Json<PresentationEditRequest>, JsonRejection>,
) -> Answer<PresentationEdited> {
    known(&host, &id)?;
    let Json(request) = body?;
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

async fn render(
    State(host): State<EvalHost>,
    Path(id): Path<String>,
    body: Result<Json<PresentationRenderRequest>, JsonRejection>,
) -> Answer<PresentationRendered> {
    known(&host, &id)?;
    let Json(request) = body?;
    let slides: Option<Vec<usize>> = request
        .slides
        .map(|slides| slides.into_iter().map(|n| n.get() as usize).collect());
    let rendered = host
        .presentations
        .render(
            EvalHost::receipt::<ViewAccessLevel>(&id)?,
            &EvalHost::user(),
            slides.as_deref(),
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
    body: Result<Json<PresentationCopyRequest>, JsonRejection>,
) -> Answer<documents::domain::presentation::PresentationEditOutcome> {
    known(&host, &id)?;
    let Json(request) = body?;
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
    body: Result<Json<CreatePresentationRequest>, JsonRejection>,
) -> Answer<CreatePresentationResponse> {
    let Json(_request) = body?;
    let document_id = host.store_new(blank_deck()?)?;
    Ok(Json(CreatePresentationResponse { document_id }))
}
