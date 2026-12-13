//! Document-scoped async storage port for private Office binary assets.

use std::fmt;
use std::future::Future;
use std::str::FromStr;
use std::sync::Arc;

use opc_core::{BlobRef, ContentType, Sha256Hex, ValidationError};

use crate::error::OfficeAssetError;

const MAX_DOCUMENT_SCOPE_LEN: usize = 128;

/// Validated document identifier scoping private Office binary assets to a single document.
///
/// Rejects empty values, path separators, traversal segments, whitespace, and control
/// characters so object storage prefixes (`office-assets/{document_id}/{sha256}`) cannot
/// escape a document boundary.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetDocumentScope(String);

impl AssetDocumentScope {
    /// Parses and validates a document identifier for private asset scoping.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        const KIND: &str = "AssetDocumentScope";
        if raw.is_empty() {
            return Err(ValidationError::Empty { kind: KIND });
        }
        if raw.len() > MAX_DOCUMENT_SCOPE_LEN {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "document scope exceeds maximum length of 128 bytes",
            });
        }
        if !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(ValidationError::InvalidFormat {
                kind: KIND,
                reason: "document scope may only contain ASCII alphanumeric, '-', and '_'",
            });
        }
        Ok(Self(raw.to_owned()))
    }

    /// Underlying validated document identifier string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AssetDocumentScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for AssetDocumentScope {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl FromStr for AssetDocumentScope {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// Raw binary asset payload paired with its stored MIME [`ContentType`].
#[derive(Clone, PartialEq, Eq)]
pub struct StoredAssetBlob {
    /// Raw asset bytes retrieved from private storage.
    pub bytes: Vec<u8>,
    /// Stored MIME content type.
    pub content_type: ContentType,
}

impl fmt::Debug for StoredAssetBlob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredAssetBlob")
            .field("byte_len", &self.bytes.len())
            .field("content_type", &self.content_type)
            .finish()
    }
}

/// Verified document-scoped Office binary asset returned for authenticated reads/downloads.
#[derive(Clone, PartialEq, Eq)]
pub struct VerifiedAssetBlob {
    /// Deterministic content-addressed [`BlobRef`] (`doc:<sha256>`).
    pub blob_ref: BlobRef,
    /// Verified lowercase 64-character hexadecimal SHA-256 digest of `bytes`.
    pub sha256: Sha256Hex,
    /// Stored MIME content type.
    pub content_type: ContentType,
    /// Verified raw asset bytes.
    pub bytes: Vec<u8>,
}

impl fmt::Debug for VerifiedAssetBlob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VerifiedAssetBlob")
            .field("blob_ref", &self.blob_ref)
            .field("sha256", &self.sha256)
            .field("content_type", &self.content_type)
            .field("byte_len", &self.bytes.len())
            .finish()
    }
}

/// Async outbound port backing private document-scoped Office binary asset storage.
///
/// Implementations store raw binary parts under a private document-scoped namespace
/// (for example `office-assets/{document_id}/{sha256}` in the private document storage S3
/// bucket), never create hidden `Document` rows, and enforce `max_bytes` on download via
/// bounded streaming reads before buffering unbounded responses in memory.
pub trait AsyncAssetBlobStore: Send + Sync {
    /// Persists `bytes` scoped to `scope` under its content-addressed `sha256` and
    /// `content_type`, returning a deterministic validated [`BlobRef`] (`doc:<sha256>`).
    fn put_blob(
        &self,
        scope: &AssetDocumentScope,
        sha256: &Sha256Hex,
        content_type: &ContentType,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<BlobRef, OfficeAssetError>> + Send;

    /// Fetches the raw bytes and stored content type for `blob_ref` within `scope`,
    /// rejecting payloads larger than `max_bytes`.
    fn get_blob(
        &self,
        scope: &AssetDocumentScope,
        blob_ref: &BlobRef,
        max_bytes: usize,
    ) -> impl Future<Output = Result<StoredAssetBlob, OfficeAssetError>> + Send;
}

impl<S: AsyncAssetBlobStore + ?Sized> AsyncAssetBlobStore for &S {
    fn put_blob(
        &self,
        scope: &AssetDocumentScope,
        sha256: &Sha256Hex,
        content_type: &ContentType,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<BlobRef, OfficeAssetError>> + Send {
        (**self).put_blob(scope, sha256, content_type, bytes)
    }

    fn get_blob(
        &self,
        scope: &AssetDocumentScope,
        blob_ref: &BlobRef,
        max_bytes: usize,
    ) -> impl Future<Output = Result<StoredAssetBlob, OfficeAssetError>> + Send {
        (**self).get_blob(scope, blob_ref, max_bytes)
    }
}

impl<S: AsyncAssetBlobStore + ?Sized> AsyncAssetBlobStore for Arc<S> {
    fn put_blob(
        &self,
        scope: &AssetDocumentScope,
        sha256: &Sha256Hex,
        content_type: &ContentType,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<BlobRef, OfficeAssetError>> + Send {
        (**self).put_blob(scope, sha256, content_type, bytes)
    }

    fn get_blob(
        &self,
        scope: &AssetDocumentScope,
        blob_ref: &BlobRef,
        max_bytes: usize,
    ) -> impl Future<Output = Result<StoredAssetBlob, OfficeAssetError>> + Send {
        (**self).get_blob(scope, blob_ref, max_bytes)
    }
}
