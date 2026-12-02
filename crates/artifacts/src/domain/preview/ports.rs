//! What previews need from the outside.

use std::future::Future;

use chrono::{DateTime, Utc};

use crate::domain::error::ArtifactError;
use crate::domain::models::VersionNumber;
use crate::domain::ports::{ArtifactDocuments, ArtifactVersions};
use crate::domain::preview::models::{DuePreview, PreviewSubject, RenderFailure, RenderRequest};

/// What a render of an artifact pictures.
pub trait PreviewSubjects: Send + Sync + 'static {
    /// The owner and current version of `document_id`, or `None` when it is
    /// gone, in the trash or has no version.
    fn subject(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<PreviewSubject>, ArtifactError>> + Send;
}

/// Subjects read from the artifact's document and its versions.
pub struct DocumentSubjects<Documents, Versions> {
    /// The documents artifacts are.
    pub documents: Documents,
    /// Saved versions.
    pub versions: Versions,
}

impl<Documents: ArtifactDocuments, Versions: ArtifactVersions> PreviewSubjects
    for DocumentSubjects<Documents, Versions>
{
    async fn subject(&self, document_id: &str) -> Result<Option<PreviewSubject>, ArtifactError> {
        let Some(document) = self.documents.get(document_id).await? else {
            return Ok(None);
        };
        if document.trashed {
            return Ok(None);
        }
        let Some(version) = self.versions.current_number(document_id).await? else {
            return Ok(None);
        };
        Ok(Some(PreviewSubject {
            owner: document.owner,
            version,
        }))
    }
}

/// Renders a page in a headless browser and answers its picture.
pub trait PreviewRenderer: Send + Sync + 'static {
    /// A WebP picture of the page `request` opens.
    fn render(
        &self,
        request: &RenderRequest,
    ) -> impl Future<Output = Result<bytes::Bytes, RenderFailure>> + Send;
}

/// Which artifacts have a preview, and which wait for one.
pub trait PreviewStore: Send + Sync + 'static {
    /// A render of `document_id` is due at `due_at` (or sooner, when one
    /// already is), with its attempts counted afresh: a version was saved.
    fn request(
        &self,
        document_id: &str,
        due_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// A render of `document_id` is due now when none is and its last one
    /// finished before `stale_before` (or never did). Whether one was asked.
    fn request_if_stale(
        &self,
        document_id: &str,
        now: DateTime<Utc>,
        stale_before: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;

    /// Claim up to `limit` artifacts whose render is due at `now`, earliest
    /// first, until `lease_until`, counting one more attempt for each.
    fn claim_due(
        &self,
        now: DateTime<Utc>,
        lease_until: DateTime<Utc>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<DuePreview>, ArtifactError>> + Send;

    /// `version` of `document_id` is stored: the newest version pictured
    /// becomes at least `version`, and the render is no longer due unless it
    /// was asked for again after `due` was claimed.
    fn rendered(
        &self,
        due: &DuePreview,
        version: VersionNumber,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// The render `due` claimed is not coming: stop asking until something
    /// asks again (a save, or a reader once a day has passed).
    fn gave_up(
        &self,
        due: &DuePreview,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// The newest version of `document_id` with a stored preview.
    fn preview_version(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<VersionNumber>, ArtifactError>> + Send;
}

/// The stored preview images.
pub trait PreviewImages: Send + Sync + 'static {
    /// Store the picture of `version` of `document_id`.
    fn put_preview(
        &self,
        document_id: &str,
        version: VersionNumber,
        bytes: bytes::Bytes,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// The picture of `version` of `document_id`.
    fn get_preview(
        &self,
        document_id: &str,
        version: VersionNumber,
    ) -> impl Future<Output = Result<bytes::Bytes, ArtifactError>> + Send;
}
