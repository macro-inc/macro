//! Export an uploaded Word document: its live copy once someone has opened or
//! edited it in Macro, otherwise the upload, once its extracted parts are ready.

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

/// The rollout flag, evaluated for the document's owner: while it is off,
/// server readers of a Word document read the upload, as before.
pub const DOCX_LIVE_EXPORT_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::DOCX_LIVE_EXPORT;

/// A Word document's collaborative room: the document as edited in Macro.
pub trait DocxLiveCopy: Send + Sync {
    /// The adapter's error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Whether [`DOCX_LIVE_EXPORT_FLAG`] is on for the document. A flag that
    /// cannot be read is off.
    fn enabled(&self, document_id: &str) -> impl Future<Output = bool> + Send;

    /// The room's current version, or `None` when the document has no room.
    fn version(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;

    /// The signed URL of an export of exactly this version, if one is stored.
    fn cached(
        &self,
        document_id: &str,
        version: &str,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;

    /// Build a `.docx` from the room's current state, store it under the
    /// version it was built from and sign it.
    fn build(&self, document_id: &str)
    -> impl Future<Output = Result<LiveBuild, Self::Err>> + Send;
}

/// The outcome of [`DocxLiveCopy::build`].
#[derive(Debug, PartialEq, Eq)]
pub enum LiveBuild {
    /// The signed URL of the export.
    Ready(String),
    /// The room exists but nobody has seeded it: the upload is the document.
    Unseeded,
    /// Too many exports are being built; retry shortly.
    Busy,
    /// The room's state is past the size an export reads.
    TooLarge,
}

/// An export may be requested while the upload is still being extracted.
#[derive(Debug, PartialEq, Eq)]
pub enum DocxExport {
    /// The version exists, but the worker has not saved its parts yet, or
    /// the live export is waiting for a build slot.
    Processing,
    /// The live document is too large to export.
    TooLarge,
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
///
/// With [`DOCX_LIVE_EXPORT_FLAG`] on, a document with a seeded room exports
/// the room: edits made in Macro live only there.
#[tracing::instrument(
    name = "docx.export",
    skip_all,
    fields(document_id = %access.entity().entity_id, source, cache_hit, outcome, part_count),
    err
)]
pub async fn export_docx(
    store: &impl DocxExportStore,
    live: &impl DocxLiveCopy,
    access: EntityAccessReceipt<ViewAccessLevel>,
) -> Result<DocxExport, DocumentError> {
    if access.entity().entity_type != EntityType::Document {
        return Err(DocumentError::Unauthorized);
    }
    let document_id = &access.entity().entity_id;
    if let Some(export) = export_live(live, document_id).await? {
        tracing::Span::current().record("source", "live");
        return Ok(export);
    }
    tracing::Span::current().record("source", "bom");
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

/// The room's export, or `None` when the upload is the document: the flag is
/// off, or there is no room, or nobody has seeded it.
async fn export_live(
    live: &impl DocxLiveCopy,
    document_id: &str,
) -> Result<Option<DocxExport>, DocumentError> {
    if !live.enabled(document_id).await {
        return Ok(None);
    }
    let internal = |error| DocumentError::Internal(anyhow::Error::new(error));
    let Some(version) = live.version(document_id).await.map_err(internal)? else {
        return Ok(None);
    };
    let span = tracing::Span::current();
    if let Some(url) = live.cached(document_id, &version).await.map_err(internal)? {
        span.record("cache_hit", true);
        span.record("outcome", "ready");
        return Ok(Some(DocxExport::Ready(url)));
    }
    span.record("cache_hit", false);
    let export = match live.build(document_id).await.map_err(internal)? {
        LiveBuild::Ready(url) => DocxExport::Ready(url),
        LiveBuild::Busy => DocxExport::Processing,
        LiveBuild::TooLarge => DocxExport::TooLarge,
        LiveBuild::Unseeded => {
            span.record("outcome", "unseeded");
            return Ok(None);
        }
    };
    span.record(
        "outcome",
        match export {
            DocxExport::Ready(_) => "ready",
            DocxExport::Processing => "busy",
            DocxExport::TooLarge => "too_large",
            DocxExport::Unavailable => "unavailable",
        },
    );
    Ok(Some(export))
}

#[cfg(test)]
mod test;
