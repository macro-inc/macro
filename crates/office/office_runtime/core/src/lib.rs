//! Pure, zero-I/O runtime orchestration unifying `.docx` (`word_core`), `.pptx` (`slides_core`),
//! and `.xlsx` (`sheets_core`) over `office_assets_core`, `DocumentContentLocation` lazy upgrade,
//! full-parity export, live projection, and optimistic-concurrency CRDT edits.
//!
//! - [`OfficeFormat`]: supported Office Open XML formats and canonical MIME types.
//! - [`OfficeRuntimeError`]: typed domain, authorization, archive, asset, format, and concurrency
//!   errors.
//! - [`OfficeDocumentRepoPort`], [`LegacyArchiveStorePort`] (strictly read-only), and
//!   [`OfficeSyncRoomPort`]: async ports implemented by outbound adapters.
//! - [`OfficeDocumentRuntime`]: authorization-checked domain service orchestrating idempotent
//!   v0 lazy upgrade (preserving original S3 archives untouched), binary pre-staging, full-parity
//!   export, live projection, and bounded optimistic-concurrency edit retries.

#![deny(missing_docs)]

pub mod error;
pub mod format;
pub mod models;
pub mod ports;
pub mod service;

#[cfg(test)]
pub(crate) mod test_support;

pub use error::OfficeRuntimeError;
pub use format::{OfficeFormat, SHEETS_CONTENT_TYPE, SLIDES_CONTENT_TYPE, WORD_CONTENT_TYPE};
pub use models::{
    AppliedOfficeEdit, ExportedOfficeFile, OfficeEditOp, OfficeProjection, UpgradeOutcome,
};
pub use ports::{
    InitRoomOutcome, LegacyArchiveBytes, LegacyArchiveStorePort, OfficeDocumentRecord,
    OfficeDocumentRepoPort, OfficeSyncRoomPort, RoomSnapshot, RoomUpdateOutcome, SignedRoomState,
};
pub use service::{MAX_EDIT_ATTEMPTS, OfficeDocumentRuntime};
