//! Pure, zero-I/O runtime orchestration unifying `.docx` (`word_core`), `.pptx` (`slides_core`
//! and `pptx_engine` edits),
//! and `.xlsx`/`.xlsm` (`sheets_core`) over `office_assets_core`, `DocumentContentLocation` lazy
//! upgrade, full-parity export, live projection, private document-scoped assets, and
//! optimistic-concurrency CRDT edits.
//!
//! - [`OfficeFormat`] & [`has_unified_office_schema`]: supported Office Open XML formats,
//!   canonical MIME types, and unified Loro schema detection.
//! - [`OfficeRuntimeError`]: typed domain, authorization, archive, asset, format, and concurrency
//!   errors.
//! - [`OfficeDocumentRepoPort`], [`LegacyArchiveStorePort`] (strictly read-only),
//!   [`OfficeSyncRoomPort`], and [`OfficeComputeExecutorPort`]: async ports implemented by
//!   outbound adapters.
//! - [`OfficeDocumentRuntime`] & [`OfficeRuntimeService`]: authorization-checked domain service
//!   orchestrating idempotent v0 lazy upgrade (preserving original S3 archives untouched),
//!   document-scoped binary pre-staging, full-parity export, live projection, direct asset
//!   upload/download, and bounded optimistic-concurrency edit retries.

#![deny(missing_docs)]

pub mod error;
pub mod format;
pub mod models;
pub mod ports;
pub mod service;
mod slides_migration;
mod word_migration;

#[cfg(test)]
pub(crate) mod test_support;

pub use error::OfficeRuntimeError;
pub use format::{
    OfficeFormat, SHEETS_CONTENT_TYPE, SHEETS_MACRO_CONTENT_TYPE, SLIDES_CONTENT_TYPE,
    WORD_CONTENT_TYPE, has_unified_office_schema,
};
pub use models::{
    AppliedOfficeEdit, AppliedPresentationEdit, ExportedOfficeFile, OfficeEditOp, OfficeProjection,
    OpenedOfficeDocument, ProjectedOfficeDocument, SyncedOfficeExport, UpgradeOutcome,
};
pub use ports::{
    InitRoomOutcome, InlineComputeExecutor, LegacyArchiveBytes, LegacyArchiveStorePort,
    OfficeComputeExecutorPort, OfficeDocumentRecord, OfficeDocumentRepoPort, OfficeSyncRoomPort,
    RoomSnapshot, RoomUpdateOutcome, SignedRoomState,
};
pub use service::{MAX_EDIT_ATTEMPTS, OfficeDocumentRuntime, OfficeRuntimeService};
