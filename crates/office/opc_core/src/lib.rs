//! Pure-Rust, zero-I/O, wasm-safe ECMA-376 Open Packaging Conventions (OPC) foundation.
//!
//! `opc_core` provides only what `.docx`, `.pptx`, and `.xlsx` genuinely share:
//!
//! - Validated OPC value newtypes ([`PartPath`], [`RelId`], [`RelType`], [`ContentType`],
//!   [`BlobRef`], [`Sha256Hex`], [`XmlFragment`], [`AssetDescriptor`], [`IdSource`], [`RelSource`]).
//! - [`OpcPackage`]: lossless ZIP container with raw compressed entry passthrough and
//!   ECMA-376 invariant validation.
//! - [`ContentTypes`] (`[Content_Types].xml`) and [`Relationships`] (`.rels` graph) with
//!   verbatim XML preservation when unmodified.
//! - [`RawGuard`]: content-hashed XML passthrough guard for lossless round-tripping.
//! - [`AssetStore`] + [`extract_binary_part`] / [`materialize_binary_part`] for offloading
//!   binary assets with SHA-256 verification.
//! - [`OfficeEngine`]: shared zero-I/O CRDT engine trait over [`loro::LoroDoc`].

#![deny(missing_docs)]

pub mod asset;
pub mod content_types;
pub mod engine;
pub mod error;
pub mod package;
pub mod raw_guard;
pub mod rels;
pub mod types;
pub mod zip_io;

pub use asset::{AssetStore, extract_binary_part, materialize_binary_part};
pub use content_types::ContentTypes;
pub use engine::{EditSummary, OfficeEngine};
pub use error::{AssetError, OpcError, OpcInvariantViolation, ValidationError};
pub use package::{OpcPackage, PartEntry};
pub use raw_guard::RawGuard;
pub use rels::{Relationship, RelationshipTarget, Relationships};
pub use types::{
    AssetDescriptor, BlobRef, ContentType, IdSource, PartPath, RelId, RelSource, RelType,
    Sha256Hex, XmlFragment, percent_decode,
};
pub use zip_io::{
    DEFAULT_MAX_ENTRIES, DEFAULT_MAX_PART_SIZE, DEFAULT_MAX_TOTAL_SIZE, PackageLimits,
};
