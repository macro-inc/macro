//! Pure, zero-I/O domain orchestration for offloading Office binary parts
//! (`.docx`, `.pptx`, `.xlsx`, `.xlsm` media, fonts, and embedded objects) to a
//! document-scoped private [`AsyncAssetBlobStore`] without creating hidden `Document` rows.
//!
//! - [`AssetDocumentScope`], [`StoredAssetBlob`], [`VerifiedAssetBlob`], and
//!   [`AsyncAssetBlobStore`]: document-scoped async storage port implemented by outbound adapters.
//! - [`AssetPolicy`] & [`asset_upload_filename`]: validated size/concurrency budgets
//!   and deterministic ASCII-safe upload naming.
//! - [`StagedAssetStore`] & [`collect_loro_asset_descriptors`]: pre-populated synchronous
//!   [`opc_core::AssetStore`] with SHA-256 verification and fail-closed Loro index reading.
//! - [`OfficeAssetOrchestrator`]: bounded-concurrency pre-staging for `import`,
//!   prefetching with length + SHA-256 verification for `export`, and direct verified
//!   upload/download for authenticated document asset routes.

#![deny(missing_docs)]

pub mod error;
pub mod policy;
pub mod ports;
pub mod service;
pub mod staged;

pub use error::OfficeAssetError;
pub use policy::{
    AssetPolicy, AssetPolicyError, DEFAULT_MAX_ASSET_BYTES, DEFAULT_MAX_BATCH_BYTES,
    DEFAULT_MAX_CONCURRENCY, asset_upload_filename,
};
pub use ports::{AssetDocumentScope, AsyncAssetBlobStore, StoredAssetBlob, VerifiedAssetBlob};
pub use service::{
    ExtractedPackageBinary, OfficeAssetOrchestrator, extract_package_binaries, is_binary_part,
};
pub use staged::{OPC_ASSETS_CONTAINER, StagedAssetStore, collect_loro_asset_descriptors};
