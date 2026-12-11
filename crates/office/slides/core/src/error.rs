//! Error types for the pure-Rust PresentationML (`slides_core`) engine.

use opc_core::{OpcError, PartPath, ValidationError};

use crate::types::{ShapeId, SlideId};

/// Errors returned by [`crate::SlidesEngine`] import, export, edit, and projection operations.
#[derive(Debug, thiserror::Error)]
pub enum SlidesError {
    /// Underlying OPC container, relationship, content-type, or asset store failure.
    #[error(transparent)]
    Opc(#[from] OpcError),

    /// Value validation failed while parsing an identifier or OPC primitive.
    #[error(transparent)]
    Validation(#[from] ValidationError),

    /// Underlying Loro CRDT container operation failed.
    #[error("loro CRDT error: {0}")]
    Loro(String),

    /// The package's main `officeDocument` part is not a PresentationML presentation.
    #[error(
        "package main part {part} is not a PresentationML presentation (content type: {content_type:?})"
    )]
    NotPresentation {
        /// Canonical path of the resolved main document part.
        part: PartPath,
        /// Content type recorded in `[Content_Types].xml`, if any.
        content_type: Option<String>,
    },

    /// PresentationML XML parsing or structural rewriting failed.
    #[error("malformed PresentationML XML in {part}: {message}")]
    Xml {
        /// Part where XML processing failed.
        part: String,
        /// Diagnostic description.
        message: String,
    },

    /// Referenced slide does not exist in the deck.
    #[error("slide not found: {0}")]
    SlideNotFound(SlideId),

    /// Attempted to create or duplicate a slide using an identifier already in use.
    #[error("duplicate slide id: {0}")]
    DuplicateSlideId(SlideId),

    /// Referenced slide position is out of bounds for the current deck length.
    #[error("slide index {index} out of bounds for deck of {len} slides")]
    SlideIndexOutOfBounds {
        /// Requested target index.
        index: usize,
        /// Current number of live slides in the deck.
        len: usize,
    },

    /// Referenced shape text body does not exist on the target slide.
    #[error("shape {shape_id} not found on slide {slide_id}")]
    ShapeNotFound {
        /// Slide containing the lookup.
        slide_id: SlideId,
        /// Shape identifier that was not found.
        shape_id: ShapeId,
    },

    /// Referenced paragraph index is out of bounds for the target shape text body.
    #[error(
        "paragraph index {paragraph_index} out of bounds for shape {shape_id} on slide {slide_id} \
         (paragraph count: {paragraph_count})"
    )]
    ParagraphOutOfBounds {
        /// Slide identifier.
        slide_id: SlideId,
        /// Shape identifier.
        shape_id: ShapeId,
        /// Requested zero-based paragraph index.
        paragraph_index: usize,
        /// Current number of paragraphs in the shape text body.
        paragraph_count: usize,
    },

    /// Character offset or deletion range exceeded the target paragraph's Unicode scalar length.
    #[error("character range {offset}..{end} out of bounds for paragraph of length {len}")]
    CharOffsetOutOfBounds {
        /// Requested start offset (Unicode scalar values).
        offset: usize,
        /// Requested exclusive end offset (Unicode scalar values).
        end: usize,
        /// Current paragraph length (Unicode scalar values).
        len: usize,
    },

    /// Referenced binary asset part does not exist in the document.
    #[error("binary asset part not found: {0}")]
    AssetNotFound(PartPath),

    /// CRDT document state is missing required containers/fields or contains invalid JSON.
    #[error("corrupt slides CRDT state: {0}")]
    CorruptState(String),
}
