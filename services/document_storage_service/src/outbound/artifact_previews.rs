//! The renderer behind artifact previews: the AI editing worker's headless
//! browser (`POST /artifact-preview`), which opens the page in the web app's
//! render host and answers a WebP picture.

use std::time::Duration;

use artifacts::domain::preview::models::{RenderFailure, RenderRequest};
use artifacts::domain::preview::ports::PreviewRenderer;
use reqwest::StatusCode;
use serde::Serialize;

/// Longer than the worker's own 20-second cap, so it answers first.
const RENDER_TIMEOUT: Duration = Duration::from_secs(30);

/// What the worker takes. The frame URL and credential are secrets: never
/// logged, and the worker redacts them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RenderBody<'a> {
    document_id: &'a str,
    version: u32,
    frame_url: &'a str,
    credential: Option<&'a str>,
    own_database_id: Option<uuid::Uuid>,
}

/// The worker, called with the organization's internal key.
pub(crate) struct WorkerPreviewRenderer {
    client: reqwest::Client,
    url: String,
    internal_auth_key: String,
}

impl WorkerPreviewRenderer {
    /// Renders through the worker at `worker_url`.
    pub(crate) fn new(worker_url: &str, internal_auth_key: String) -> Result<Self, reqwest::Error> {
        Ok(Self {
            client: reqwest::Client::builder().timeout(RENDER_TIMEOUT).build()?,
            url: format!("{}/artifact-preview", worker_url.trim_end_matches('/')),
            internal_auth_key,
        })
    }
}

impl PreviewRenderer for WorkerPreviewRenderer {
    #[tracing::instrument(
        name = "artifact.preview.worker",
        skip_all,
        fields(document_id = %request.document_id, version = request.version, status = tracing::field::Empty)
    )]
    async fn render(&self, request: &RenderRequest) -> Result<axum::body::Bytes, RenderFailure> {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .client
            .post(&self.url)
            .headers(headers)
            .header("x-internal-auth-key", &self.internal_auth_key)
            .json(&RenderBody {
                document_id: &request.document_id,
                version: request.version,
                frame_url: &request.frame_url,
                credential: request.credential.as_deref(),
                own_database_id: request.own_database_id,
            })
            .send()
            .await
            .map_err(|error| {
                // The error names the worker's URL only; the body is not in it.
                tracing::warn!(error = %error.without_url(), "the preview renderer is unreachable");
                RenderFailure::Unavailable
            })?;
        let status = response.status();
        tracing::Span::current().record("status", status.as_u16());
        match status {
            StatusCode::OK => response
                .bytes()
                .await
                .map_err(|_| RenderFailure::Unavailable),
            StatusCode::UNPROCESSABLE_ENTITY => Err(RenderFailure::PageNotReady),
            _ => Err(RenderFailure::Unavailable),
        }
    }
}
