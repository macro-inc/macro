//! Error types for the pure-Rust WordprocessingML + Lexical (`word_core`) engine.

use opc_core::{OpcError, PartPath, ValidationError};

use crate::types::BlockId;

/// Errors returned by [`crate::WordEngine`] import, export, edit, and projection operations.
#[derive(Debug, thiserror::Error)]
pub enum WordError {
    /// Underlying OPC container, relationship, content-type, or asset store failure.
    #[error(transparent)]
    Opc(#[from] OpcError),

    /// Value validation failed while parsing an identifier, heading level, or OPC primitive.
    #[error(transparent)]
    Validation(#[from] ValidationError),

    /// Underlying Loro CRDT container operation failed.
    #[error("loro CRDT error: {0}")]
    Loro(String),

    /// The package's main `officeDocument` part is not a WordprocessingML document.
    #[error(
        "package main part {part} is not a WordprocessingML document (content type: {content_type:?})"
    )]
    NotWordDocument {
        /// Canonical path of the resolved main document part.
        part: PartPath,
        /// Content type recorded in `[Content_Types].xml`, if any.
        content_type: Option<String>,
    },

    /// WordprocessingML XML parsing or structural rewriting failed.
    #[error("malformed WordprocessingML XML in {part}: {message}")]
    Xml {
        /// Part where XML processing failed.
        part: String,
        /// Diagnostic description.
        message: String,
    },

    /// Referenced block does not exist in the document.
    #[error("block not found: {0}")]
    BlockNotFound(BlockId),

    /// Attempted to insert a block using an identifier already in use.
    #[error("duplicate block id: {0}")]
    DuplicateBlockId(BlockId),

    /// Referenced block position is out of bounds for the current document length.
    #[error("block index {index} out of bounds for document of {len} blocks")]
    BlockIndexOutOfBounds {
        /// Requested target index.
        index: usize,
        /// Current number of live blocks in the document.
        len: usize,
    },

    /// Heading level outside the valid Lexical/Word range `1..=6`.
    #[error("invalid heading level {0}; expected 1..=6")]
    InvalidHeadingLevel(u8),

    /// Attempted a text or heading mutation on an incompatible block kind (such as an opaque block or image).
    #[error("operation not supported on block {block_id} of kind `{kind}`")]
    UnsupportedBlockOperation {
        /// Target block identifier.
        block_id: BlockId,
        /// Block kind recorded in CRDT state.
        kind: String,
    },

    /// Character offset or deletion range exceeded the target block's Unicode scalar length.
    #[error("character range {offset}..{end} out of bounds for block text of length {len}")]
    CharOffsetOutOfBounds {
        /// Requested start offset (Unicode scalar values).
        offset: usize,
        /// Requested exclusive end offset (Unicode scalar values).
        end: usize,
        /// Current block text length (Unicode scalar values).
        len: usize,
    },

    /// Referenced binary asset part does not exist in the document.
    #[error("binary asset part not found: {0}")]
    AssetNotFound(PartPath),

    /// CRDT document state is missing required containers/fields or contains invalid JSON.
    #[error("corrupt word CRDT state: {0}")]
    CorruptState(String),
}
