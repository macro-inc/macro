//! The preview use cases the HTTP adapter and the renderer loop call.

use std::future::Future;

use chrono::{DateTime, Utc};

use crate::domain::error::ArtifactError;
use crate::domain::preview::models::PreviewImage;

/// Reading previews.
pub trait PreviewsApi: Send + Sync + 'static {
    /// The stored preview of `document_id`'s newest pictured version, for a
    /// reader the caller has already checked gets the artifact's own view.
    /// Asks for a new render when the last one is a day old or never came.
    fn preview(
        &self,
        document_id: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<PreviewImage, ArtifactError>> + Send;
}

/// Rendering the previews that are due.
pub trait PreviewRendering: Send + Sync + 'static {
    /// Render up to `limit` due previews, one after another. How many were
    /// claimed.
    fn render_due(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> impl Future<Output = Result<usize, ArtifactError>> + Send;
}

impl<T: PreviewsApi> PreviewsApi for std::sync::Arc<T> {
    fn preview(
        &self,
        document_id: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<PreviewImage, ArtifactError>> + Send {
        T::preview(self, document_id, now)
    }
}

impl<T: PreviewRendering> PreviewRendering for std::sync::Arc<T> {
    fn render_due(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> impl Future<Output = Result<usize, ArtifactError>> + Send {
        T::render_due(self, now, limit)
    }
}
