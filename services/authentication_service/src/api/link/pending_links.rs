use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};

/// A Gmail or Outlook connect refused because the user already has as many
/// connect attempts pending as they may.
#[derive(Debug, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct TooManyPendingLinksResponse {
    pub message: String,
    /// When enough pending attempts lapse for a new connect to start.
    pub retry_at: DateTime<Utc>,
}

/// The 429 both inbox connect routes answer with.
pub(in crate::api) fn too_many_pending_links(message: String, retry_at: DateTime<Utc>) -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        Json(TooManyPendingLinksResponse { message, retry_at }),
    )
        .into_response()
}
