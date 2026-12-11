//! Error and invariant-violation types for [`crate`].

use crate::types::{BlobRef, PartPath, RelId, Sha256Hex};

/// Validation failure when constructing a strongly typed OPC value.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ValidationError {
    /// The input was empty where a non-empty value is required.
    #[error("{kind} must not be empty")]
    Empty {
        /// Human-readable kind of value being validated.
        kind: &'static str,
    },
    /// A part path attempted directory traversal or used `.` / `..` segments.
    #[error("invalid path traversal in {kind}: {reason}")]
    PathTraversal {
        /// Human-readable kind of value being validated.
        kind: &'static str,
        /// Explanation of why traversal was rejected.
        reason: &'static str,
    },
    /// A value did not conform to its required format or character set.
    #[error("invalid {kind}: {reason}")]
    InvalidFormat {
        /// Human-readable kind of value being validated.
        kind: &'static str,
        /// Explanation of why the value failed validation.
        reason: &'static str,
    },
    /// Bytes were not valid UTF-8.
    #[error("invalid UTF-8 in {kind}: {source}")]
    InvalidUtf8 {
        /// Human-readable kind of value being validated.
        kind: &'static str,
        /// Underlying UTF-8 error.
        #[source]
        source: std::string::FromUtf8Error,
    },
}

/// Errors produced by an [`crate::AssetStore`] implementation.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AssetError {
    /// No asset exists for the requested [`BlobRef`].
    #[error("asset not found: {0}")]
    NotFound(BlobRef),
    /// Retrieved asset bytes did not match the expected SHA-256 digest.
    #[error("asset hash mismatch for {blob_ref}: expected {expected}, actual {actual}")]
    HashMismatch {
        /// Reference to the corrupted or mismatched blob.
        blob_ref: BlobRef,
        /// Digest recorded in the document.
        expected: Sha256Hex,
        /// Digest computed over the returned bytes.
        actual: Sha256Hex,
    },
    /// Retrieved asset byte length did not match the recorded descriptor.
    #[error(
        "asset length mismatch for {blob_ref}: expected {expected} bytes, actual {actual} bytes"
    )]
    LengthMismatch {
        /// Reference to the mismatched blob.
        blob_ref: BlobRef,
        /// Expected byte length.
        expected: u64,
        /// Actual byte length.
        actual: u64,
    },
    /// Asset exceeded the store's configured size limit.
    #[error("asset too large: {byte_len} bytes exceeds limit of {limit} bytes")]
    TooLarge {
        /// Size of the rejected asset.
        byte_len: u64,
        /// Maximum permitted size.
        limit: u64,
    },
    /// Underlying storage failure.
    #[error("asset storage error: {0}")]
    Storage(String),
}

/// Errors returned by OPC container, XML, and asset operations.
#[derive(Debug, thiserror::Error)]
pub enum OpcError {
    /// Malformed or unsupported ZIP archive structure.
    #[error("zip error: {0}")]
    Zip(String),
    /// Unsupported archive feature (such as encryption or legacy OLE container).
    #[error("unsupported package feature: {0}")]
    Unsupported(String),
    /// Archive exceeded configured [`crate::PackageLimits`].
    #[error("package limit exceeded: {0}")]
    LimitExceeded(String),
    /// A required OPC part was absent.
    #[error("missing required part: {0}")]
    MissingPart(String),
    /// Archive contained two entries that collide under case-insensitive OPC naming.
    #[error("duplicate part name in archive: {0}")]
    DuplicatePart(PartPath),
    /// A part had no registered content type in `[Content_Types].xml`.
    #[error("missing content type for part: {0}")]
    MissingContentType(PartPath),
    /// A `.rels` part attempted to insert a duplicate relationship id.
    #[error("duplicate relationship id: {0}")]
    DuplicateRelId(RelId),
    /// XML parsing failed in `[Content_Types].xml` or a `.rels` part.
    #[error("malformed XML in {part}: {message}")]
    Xml {
        /// Part where XML parsing failed.
        part: String,
        /// Parser diagnostic message.
        message: String,
    },
    /// Value validation failed while reading or resolving an OPC structure.
    #[error(transparent)]
    Validation(#[from] ValidationError),
    /// Asset store operation failed.
    #[error(transparent)]
    Asset(#[from] AssetError),
}

/// A structural ECMA-376 invariant violation found in an [`crate::OpcPackage`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OpcInvariantViolation {
    /// `[Content_Types].xml` is missing from the package.
    #[error("missing /[Content_Types].xml")]
    MissingContentTypes,
    /// A part in the package has no matching Override or Default content type.
    #[error("part {part} has no content type in /[Content_Types].xml")]
    MissingPartContentType {
        /// Part lacking a content type.
        part: PartPath,
    },
    /// An Override in `[Content_Types].xml` points to a part that does not exist.
    #[error("dangling content-type override for nonexistent part {part}")]
    DanglingContentTypeOverride {
        /// Nonexistent part referenced by an Override.
        part: PartPath,
    },
    /// A `.rels` part failed to parse as valid OPC relationships XML.
    #[error("malformed relationships part {rels_part}: {reason}")]
    MalformedRelsPart {
        /// Path of the malformed `.rels` part.
        rels_part: PartPath,
        /// Parse error description.
        reason: String,
    },
    /// Two `<Relationship>` elements in the same `.rels` part share one `Id`.
    #[error("duplicate relationship id {rel_id} in {rels_part}")]
    DuplicateRelId {
        /// Path of the `.rels` part.
        rels_part: PartPath,
        /// Duplicated relationship id.
        rel_id: RelId,
    },
    /// An internal relationship target could not be resolved to a valid [`PartPath`].
    #[error("invalid internal relationship target `{target}` ({rel_id}) in {rels_part}: {reason}")]
    InvalidRelTarget {
        /// Path of the `.rels` part.
        rels_part: PartPath,
        /// Relationship id.
        rel_id: RelId,
        /// Raw target string from the XML.
        target: String,
        /// Validation error reason.
        reason: String,
    },
    /// An internal relationship target resolved to a part missing from the package.
    #[error("dangling internal relationship {rel_id} in {rels_part} -> {resolved_target}")]
    DanglingRelTarget {
        /// Path of the `.rels` part.
        rels_part: PartPath,
        /// Relationship id.
        rel_id: RelId,
        /// Resolved target path that does not exist in the package.
        resolved_target: PartPath,
    },
}
