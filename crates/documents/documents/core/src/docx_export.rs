//! Export an uploaded Word document only after its extracted parts are ready.

use chrono::{DateTime, TimeDelta, Utc};
use entity_access_core::models::{EntityAccessReceipt, EntityType, ViewAccessLevel};
use shared_types::document::BomPart;
use std::future::Future;

use super::models::DocumentError;

/// How long after a Word upload its parts or kept original can still arrive.
/// The unzip step runs on the upload's storage event, retried for hours at
/// most, and the upload bucket expires the file a day after it lands.
pub const UPLOAD_RETENTION: TimeDelta = TimeDelta::days(1);

/// What document storage holds for a document whose upload has no parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadWithoutParts {
    /// The original upload, kept because it had no Word parts: its signed
    /// download URL.
    KeptOriginal(String),
    /// No original was kept for the document, created at this time.
    NotKept {
        /// When the document was created, just before its upload.
        created_at: DateTime<Utc>,
    },
}

/// Persistence capabilities for exporting an uploaded DOCX.
#[cfg_attr(test, mockall::automock(type Err = std::io::Error;))]
pub trait DocxExportStore: Send + Sync {
    /// The adapter's persistence error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Read the latest version's parts from the primary database. The unzip
    /// worker inserts these atomically after their objects have been stored.
    fn parts(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Vec<BomPart>, Self::Err>> + Send;

    /// What there is to download for a document without parts: the original
    /// upload, which is kept only when the upload had no Word parts to read.
    fn without_parts(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<UploadWithoutParts, Self::Err>> + Send;

    /// Export this exact set of parts and return its signed download URL.
    /// Cache identity must include the parts, so incomplete legacy exports
    /// and exports of earlier versions cannot be reused.
    fn export_parts(
        &self,
        document_id: &str,
        parts: Vec<BomPart>,
    ) -> impl Future<Output = Result<String, Self::Err>> + Send;
}

/// An export may be requested while the upload is still being extracted.
#[derive(Debug, PartialEq, Eq)]
pub enum DocxExport {
    /// The version exists, but the worker has not saved its parts yet.
    Processing,
    /// No parts and no kept original, and the upload is past the time either
    /// could still arrive: there is nothing to download.
    Unavailable,
    /// A signed URL for a complete export.
    Ready(String),
}

/// Readiness is determined by the parts, independently of PDF conversion or
/// the legacy `uploaded` flag. Never cache the absence of parts as an empty ZIP.
/// An upload without Word parts never gets any: its kept original is the
/// download. A document with neither, older than [`UPLOAD_RETENTION`], never
/// will.
#[tracing::instrument(skip_all, fields(document_id = %access.entity().entity_id, part_count), err)]
pub async fn export_docx(
    store: &impl DocxExportStore,
    access: EntityAccessReceipt<ViewAccessLevel>,
) -> Result<DocxExport, DocumentError> {
    if access.entity().entity_type != EntityType::Document {
        return Err(DocumentError::Unauthorized);
    }
    let document_id = &access.entity().entity_id;
    let parts = store
        .parts(document_id)
        .await
        .map_err(|error| DocumentError::Internal(error.into()))?;
    tracing::Span::current().record("part_count", parts.len());
    if parts.is_empty() {
        let without_parts = store
            .without_parts(document_id)
            .await
            .map_err(|error| DocumentError::Internal(error.into()))?;
        return Ok(match without_parts {
            UploadWithoutParts::KeptOriginal(url) => {
                tracing::info!("DOCX export serving the original of an upload without parts");
                DocxExport::Ready(url)
            }
            UploadWithoutParts::NotKept { created_at }
                if Utc::now() - created_at > UPLOAD_RETENTION =>
            {
                tracing::info!("DOCX export has nothing to serve: no parts and no kept original");
                DocxExport::Unavailable
            }
            UploadWithoutParts::NotKept { .. } => {
                tracing::info!("DOCX export waiting for upload extraction");
                DocxExport::Processing
            }
        });
    }
    Ok(DocxExport::Ready(
        store
            .export_parts(document_id, parts)
            .await
            .map_err(|error| DocumentError::Internal(error.into()))?,
    ))
}

#[cfg(test)]
mod test;
