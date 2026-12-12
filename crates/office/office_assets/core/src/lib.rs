//! Pure, zero-I/O domain orchestration for offloading Office binary parts
//! (`.docx`, `.pptx`, `.xlsx` media, fonts, and embedded objects) to an
//! [`AsyncAssetBlobStore`] without creating hidden `Document` rows.
//!
//! - [`AsyncAssetBlobStore`]: async storage port implemented by outbound adapters.
//! - [`AssetPolicy`] & [`asset_upload_filename`]: validated size/concurrency budgets
//!   and deterministic ASCII-safe upload naming.
//! - [`StagedAssetStore`] & [`collect_loro_asset_descriptors`]: pre-populated synchronous
//!   [`opc_core::AssetStore`] with SHA-256 verification and fail-closed Loro index reading.
//! - [`OfficeAssetOrchestrator`]: bounded-concurrency pre-staging for `import` and
//!   prefetching with length + SHA-256 verification for `export`.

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
pub use ports::AsyncAssetBlobStore;
pub use service::{OfficeAssetOrchestrator, is_binary_part};
pub use staged::{OPC_ASSETS_CONTAINER, StagedAssetStore, collect_loro_asset_descriptors};
