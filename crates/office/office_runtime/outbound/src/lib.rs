//! Concrete outbound adapters implementing [`office_runtime_core`] ports over `sync_service`,
//! `documents_core::ports::DocumentRepo`, read-only legacy S3 archives, and bounded Tokio
//! `spawn_blocking` execution.
//!
//! - [`SyncServiceOfficeRoom`] — [`office_runtime_core::OfficeSyncRoomPort`] backed by
//!   [`sync_service_client::SyncServiceClient`].
//! - [`DocumentsCoreOfficeRepo`] — [`office_runtime_core::OfficeDocumentRepoPort`] wrapping any
//!   [`documents_core::ports::DocumentRepo`].
//! - [`S3LegacyOfficeArchive`] — strictly read-only [`office_runtime_core::LegacyArchiveStorePort`]
//!   reading immutable v0 S3 archives and BOM part sets without ever mutating or deleting them.
//! - [`TokioBlockingComputeExecutor`] — [`office_runtime_core::OfficeComputeExecutorPort`]
//!   offloading synchronous engine work onto `tokio::task::spawn_blocking` under a semaphore.
//! - [`OfficeRuntimeWordAdapter`] / [`OfficeRuntimePresentationAdapter`] — `documents_core`'s
//!   Word and live presentation ports over [`office_runtime_core::OfficeDocumentRuntime`].

#![deny(missing_docs)]

pub mod compute_executor;
pub mod document_repo;
pub mod legacy_s3;
pub mod presentation_adapter;
pub mod sync_room;
pub mod word_adapter;

#[cfg(test)]
mod test_support;

pub use compute_executor::{
    DEFAULT_COMPUTE_ACQUIRE_TIMEOUT, DEFAULT_MAX_CONCURRENT_COMPUTE, TokioBlockingComputeExecutor,
};
pub use document_repo::DocumentsCoreOfficeRepo;
pub use legacy_s3::{
    DEFAULT_MAX_LEGACY_ARCHIVE_BYTES, PART_DOWNLOADS, S3LegacyOfficeArchive, assemble_bom_zip,
};
pub use presentation_adapter::OfficeRuntimePresentationAdapter;
pub use sync_room::SyncServiceOfficeRoom;
pub use word_adapter::OfficeRuntimeWordAdapter;
