//! Async storage port for Office binary assets.

use std::future::Future;
use std::sync::Arc;

use macro_user_id::user_id::MacroUserIdStr;
use opc_core::{BlobRef, ContentType};

use crate::error::OfficeAssetError;

/// Async outbound port backing Office binary asset storage (for example `static_file_service`).
///
/// Implementations store raw binary parts without creating hidden `Document` rows and
/// enforce `max_bytes` on download before buffering unbounded responses in memory.
pub trait AsyncAssetBlobStore: Send + Sync {
    /// Persists `bytes` owned by `owner` under `filename` and `content_type`, returning a
    /// validated [`BlobRef`].
    fn put_blob(
        &self,
        owner: &MacroUserIdStr<'_>,
        filename: &str,
        content_type: &ContentType,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<BlobRef, OfficeAssetError>> + Send;

    /// Fetches the raw bytes for `blob_ref`, rejecting payloads larger than `max_bytes`.
    fn get_blob(
        &self,
        blob_ref: &BlobRef,
        max_bytes: usize,
    ) -> impl Future<Output = Result<Vec<u8>, OfficeAssetError>> + Send;
}

impl<S: AsyncAssetBlobStore + ?Sized> AsyncAssetBlobStore for &S {
    fn put_blob(
        &self,
        owner: &MacroUserIdStr<'_>,
        filename: &str,
        content_type: &ContentType,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<BlobRef, OfficeAssetError>> + Send {
        (**self).put_blob(owner, filename, content_type, bytes)
    }

    fn get_blob(
        &self,
        blob_ref: &BlobRef,
        max_bytes: usize,
    ) -> impl Future<Output = Result<Vec<u8>, OfficeAssetError>> + Send {
        (**self).get_blob(blob_ref, max_bytes)
    }
}

impl<S: AsyncAssetBlobStore + ?Sized> AsyncAssetBlobStore for Arc<S> {
    fn put_blob(
        &self,
        owner: &MacroUserIdStr<'_>,
        filename: &str,
        content_type: &ContentType,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<BlobRef, OfficeAssetError>> + Send {
        (**self).put_blob(owner, filename, content_type, bytes)
    }

    fn get_blob(
        &self,
        blob_ref: &BlobRef,
        max_bytes: usize,
    ) -> impl Future<Output = Result<Vec<u8>, OfficeAssetError>> + Send {
        (**self).get_blob(blob_ref, max_bytes)
    }
}
