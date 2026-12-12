//! Outbound storage adapters bridging [`office_assets_core`] and [`opc_core::AssetStore`]
//! to `static_file_service` without creating hidden `Document` rows.
//!
//! - [`StaticFileAssetBlobStore`]: [`office_assets_core::AsyncAssetBlobStore`] adapter backed
//!   by [`static_file_service_client::StaticFileServiceClient`].
//! - [`BlockingAssetBridge`] & [`run_engine_blocking`]: synchronous [`opc_core::AssetStore`]
//!   bridge for `tokio::task::spawn_blocking` callers running pure sync [`opc_core::OfficeEngine`]
//!   methods with cache hits, budget enforcement, SHA-256 verification, and on-demand fallback.

#![deny(missing_docs)]

pub mod blocking_bridge;
pub mod sfs_store;

#[cfg(test)]
mod test_support;

pub use blocking_bridge::{BlockingAssetBridge, BlockingBridgeError, run_engine_blocking};
pub use sfs_store::StaticFileAssetBlobStore;
