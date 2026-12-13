//! Outbound storage adapters bridging [`office_assets_core`] and [`opc_core::AssetStore`]
//! to private document-scoped S3 storage (`office-assets/{document_id}/{sha256}`) without
//! creating hidden `Document` rows or exposing objects over a public CDN.
//!
//! - [`DocumentS3AssetBlobStore`]: [`office_assets_core::AsyncAssetBlobStore`] adapter backed
//!   by `aws_sdk_s3::Client` and the private document storage bucket.
//! - [`office_asset_prefix`], [`office_asset_key`], [`copy_document_assets`], and
//!   [`delete_document_assets`]: document-scoped S3 key and lifecycle helpers.
//! - [`BlockingAssetBridge`] & [`run_engine_blocking`]: synchronous [`opc_core::AssetStore`]
//!   bridge for `tokio::task::spawn_blocking` callers running pure sync [`opc_core::OfficeEngine`]
//!   methods with cache hits, budget enforcement, SHA-256 verification, and on-demand fallback.

#![deny(missing_docs)]

pub mod blocking_bridge;
pub mod s3_store;

#[cfg(test)]
mod test_support;

pub use blocking_bridge::{BlockingAssetBridge, BlockingBridgeError, run_engine_blocking};
pub use s3_store::{
    DocumentS3AssetBlobStore, copy_document_assets, delete_document_assets, office_asset_key,
    office_asset_prefix,
};
