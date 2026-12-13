//! Domain errors for Office document runtime orchestration.

use documents_core::content::DocumentContentFailure;
use office_assets_core::OfficeAssetError;
use thiserror::Error;

/// Errors returned by [`crate::OfficeDocumentRuntime`] and its outbound ports.
#[derive(Debug, Error)]
pub enum OfficeRuntimeError {
    /// Caller's [`entity_access_core::models::EntityAccessReceipt`] does not authorize a
    /// `Document` entity, or the sync-service permission grant was rejected.
    #[error("unauthorized document access")]
    Unauthorized,

    /// The requested document (or its collaborative room during a signed read/write) does not exist.
    #[error("office document not found")]
    NotFound,

    /// The document's file type is not `.docx`, `.pptx`, `.xlsx`, or `.xlsm`, or the edit
    /// operation does not match the document's format.
    #[error("unsupported office file type")]
    UnsupportedFileType,

    /// Caller supplied an invalid asset identifier, MIME type, document scope, or empty payload.
    #[error("invalid office asset request: {0}")]
    InvalidAsset(String),

    /// Caller supplied an invalid or malformed request payload.
    #[error("invalid office request: {0}")]
    InvalidRequest(String),

    /// The legacy v0 archive is still being uploaded or extracted into BOM parts.
    #[error("legacy office archive is still pending")]
    LegacyArchivePending,

    /// No legacy v0 archive bytes are available to initialize the collaborative room.
    #[error("legacy office archive is missing")]
    LegacyArchiveMissing,

    /// The document's content preparation permanently failed (for example password-protected or
    /// damaged file) and cannot be upgraded.
    #[error("legacy office archive preparation permanently failed: {0:?}")]
    LegacyArchiveFailed(Option<DocumentContentFailure>),

    /// An existing collaborative room uses a legacy non-unified schema (for example `docxMeta` or
    /// `pptxMeta`) and cannot be reconciled into the unified Office runtime without migration.
    #[error("collaborative room uses a legacy non-unified office schema")]
    LegacyRoomSchema,

    /// Optimistic-concurrency retries or compute worker slots were exhausted; caller should retry.
    #[error("office room edit conflict after maximum retry attempts")]
    ConflictBusy,

    /// The collaborative room snapshot or incremental update exceeded the sync service size limit.
    #[error("office room state exceeds sync service size limit")]
    RoomStateTooLarge,

    /// The collaborative room snapshot or state is corrupt or inconsistent.
    #[error("invalid office room state: {0}")]
    InvalidRoomState(String),

    /// Offloaded binary asset staging, verification, or prefetch failed.
    #[error("office asset error: {0}")]
    Asset(#[from] OfficeAssetError),

    /// WordprocessingML (`.docx`) engine failure.
    #[error("word engine error: {0}")]
    Word(#[from] word_core::WordError),

    /// PresentationML (`.pptx`) engine failure.
    #[error("slides engine error: {0}")]
    Slides(#[from] slides_core::SlidesError),

    /// SpreadsheetML (`.xlsx`/`.xlsm`) engine failure.
    #[error("sheets engine error: {0}")]
    Sheets(#[from] sheets_core::SheetsError),

    /// Underlying persistence, storage, or transport adapter failure.
    #[error("office runtime backend error: {0}")]
    Backend(String),
}

impl OfficeRuntimeError {
    /// Stable, content-free error kind label suitable for structured log fields.
    pub fn kind_str(&self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::NotFound => "not_found",
            Self::UnsupportedFileType => "unsupported_file_type",
            Self::InvalidAsset(_) => "invalid_asset",
            Self::InvalidRequest(_) => "invalid_request",
            Self::LegacyArchivePending => "legacy_archive_pending",
            Self::LegacyArchiveMissing => "legacy_archive_missing",
            Self::LegacyArchiveFailed(_) => "legacy_archive_failed",
            Self::LegacyRoomSchema => "legacy_room_schema",
            Self::ConflictBusy => "conflict_busy",
            Self::RoomStateTooLarge => "room_state_too_large",
            Self::InvalidRoomState(_) => "invalid_room_state",
            Self::Asset(_) => "asset",
            Self::Word(_) => "word",
            Self::Slides(_) => "slides",
            Self::Sheets(_) => "sheets",
            Self::Backend(_) => "backend",
        }
    }
}
