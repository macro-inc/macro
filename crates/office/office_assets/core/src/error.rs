//! Error types for Office binary asset orchestration and storage ports.

use opc_core::{AssetError, BlobRef, OpcError, Sha256Hex, ValidationError};

/// Errors produced by Office binary asset storage, validation, and orchestration.
#[derive(Debug, thiserror::Error)]
pub enum OfficeAssetError {
    /// No stored blob exists for the requested [`BlobRef`].
    #[error("office asset not found: {0}")]
    NotFound(BlobRef),
    /// A single binary asset exceeded the configured per-asset byte limit.
    #[error("office asset too large: {byte_len} bytes exceeds limit of {limit} bytes")]
    TooLarge {
        /// Size of the rejected asset in bytes.
        byte_len: u64,
        /// Configured per-asset maximum in bytes.
        limit: u64,
    },
    /// Aggregate binary asset bytes for a batch exceeded the configured batch budget.
    #[error(
        "office asset batch budget exceeded: {total_bytes} bytes exceeds limit of {limit} bytes"
    )]
    BatchBudgetExceeded {
        /// Cumulative size of the batch in bytes.
        total_bytes: u64,
        /// Configured batch maximum in bytes.
        limit: u64,
    },
    /// Retrieved asset bytes did not match the expected SHA-256 digest.
    #[error("office asset hash mismatch for {blob_ref}: expected {expected}, actual {actual}")]
    HashMismatch {
        /// Reference to the mismatched blob.
        blob_ref: BlobRef,
        /// Digest recorded in the document or caller expectation.
        expected: Sha256Hex,
        /// Digest computed over the returned bytes.
        actual: Sha256Hex,
    },
    /// Retrieved asset byte length did not match the recorded descriptor.
    #[error(
        "office asset length mismatch for {blob_ref}: expected {expected} bytes, actual {actual} bytes"
    )]
    LengthMismatch {
        /// Reference to the mismatched blob.
        blob_ref: BlobRef,
        /// Expected byte length.
        expected: u64,
        /// Actual byte length returned by storage.
        actual: u64,
    },
    /// Backing storage returned an invalid blob identifier or reference.
    #[error("invalid office asset blob reference: {0}")]
    InvalidBlobRef(#[source] ValidationError),
    /// The caller supplied an invalid document scope identifier.
    #[error("invalid office asset document scope: {0}")]
    InvalidDocumentScope(#[source] ValidationError),
    /// Direct asset upload received an empty payload.
    #[error("office asset payload must not be empty")]
    EmptyPayload,
    /// The `opcAssets` Loro container or descriptor list contained corrupt or conflicting data.
    #[error("corrupt office asset index: {0}")]
    CorruptAssetIndex(String),
    /// Opening or reading an OPC package failed.
    #[error(transparent)]
    Opc(#[from] OpcError),
    /// Underlying async storage backend failed.
    #[error("office asset storage backend error: {0}")]
    Backend(String),
}

impl OfficeAssetError {
    /// Returns a fixed static error-kind label safe to emit in structured telemetry logs.
    pub fn kind_str(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "not_found",
            Self::TooLarge { .. } => "too_large",
            Self::BatchBudgetExceeded { .. } => "batch_budget_exceeded",
            Self::HashMismatch { .. } => "hash_mismatch",
            Self::LengthMismatch { .. } => "length_mismatch",
            Self::InvalidBlobRef(_) => "invalid_blob_ref",
            Self::InvalidDocumentScope(_) => "invalid_document_scope",
            Self::EmptyPayload => "empty_payload",
            Self::CorruptAssetIndex(_) => "corrupt_asset_index",
            Self::Opc(_) => "opc",
            Self::Backend(_) => "backend",
        }
    }

    /// Converts this error into an [`opc_core::AssetError`] for synchronous engine callers.
    pub fn into_asset_error(self) -> AssetError {
        self.into()
    }
}

impl From<OfficeAssetError> for AssetError {
    fn from(err: OfficeAssetError) -> Self {
        match err {
            OfficeAssetError::NotFound(blob_ref) => AssetError::NotFound(blob_ref),
            OfficeAssetError::TooLarge { byte_len, limit } => {
                AssetError::TooLarge { byte_len, limit }
            }
            OfficeAssetError::BatchBudgetExceeded { total_bytes, limit } => AssetError::TooLarge {
                byte_len: total_bytes,
                limit,
            },
            OfficeAssetError::HashMismatch {
                blob_ref,
                expected,
                actual,
            } => AssetError::HashMismatch {
                blob_ref,
                expected,
                actual,
            },
            OfficeAssetError::LengthMismatch {
                blob_ref,
                expected,
                actual,
            } => AssetError::LengthMismatch {
                blob_ref,
                expected,
                actual,
            },
            OfficeAssetError::InvalidBlobRef(validation) => {
                AssetError::Storage(format!("invalid blob reference: {validation}"))
            }
            OfficeAssetError::InvalidDocumentScope(validation) => {
                AssetError::Storage(format!("invalid document scope: {validation}"))
            }
            OfficeAssetError::EmptyPayload => {
                AssetError::Storage("office asset payload must not be empty".to_owned())
            }
            OfficeAssetError::CorruptAssetIndex(reason) => {
                AssetError::Storage(format!("corrupt asset index: {reason}"))
            }
            OfficeAssetError::Opc(opc) => AssetError::Storage(format!("opc error: {opc}")),
            OfficeAssetError::Backend(reason) => AssetError::Storage(reason),
        }
    }
}
