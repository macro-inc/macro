//! Pure-Rust, zero-I/O, wasm32-safe PresentationML (`.pptx`) format engine built on
//! [`opc_core`] and [`loro::LoroDoc`].
//!
//! `slides_core` implements [`opc_core::OfficeEngine`] with:
//!
//! - Lossless `.pptx` ↔ `LoroDoc` import/export using slide-level, shape-level,
//!   presentation-level, and `.rels`-level [`opc_core::RawGuard`] passthrough.
//! - Binary media, embedded font, and OLE offloading through [`opc_core::AssetStore`]
//!   with SHA-256 + byte-length verification and zero binary/base64 payloads in Loro.
//! - Character-level collaborative editing of shape text bodies via per-paragraph
//!   [`loro::LoroText`] containers inside [`loro::LoroMovableList`].
//! - Typed [`SlideEditOp`] mutations and deterministic [`DeckProjection`] read views.

#![deny(missing_docs)]

pub mod edit;
pub mod error;
pub mod export;
pub mod import;
pub mod project;
pub mod schema;
pub mod types;
pub mod xml_ops;

use loro::LoroDoc;
use opc_core::{AssetStore, EditSummary, OfficeEngine};

pub use edit::SlideEditOp;
pub use error::SlidesError;
pub use project::{DeckProjection, ShapeTextProjection, SlideProjection};
pub use types::{
    DML_NS, DML_NS_STRICT, MAX_OOXML_SLIDE_ID, MC_NS, MIN_OOXML_SLIDE_ID, PML_NS, PML_NS_STRICT,
    PRESENTATION_CONTENT_TYPE, PRESENTATION_MACRO_CONTENT_TYPE, ParagraphIndex, REL_NS,
    REL_NS_STRICT, SLIDE_CONTENT_TYPE, SLIDE_REL_TYPE, SLIDE_REL_TYPE_STRICT,
    SLIDESHOW_CONTENT_TYPE, SLIDESHOW_MACRO_CONTENT_TYPE, ShapeId, SlideId, SlideOrderKey,
    TEMPLATE_CONTENT_TYPE, TEMPLATE_MACRO_CONTENT_TYPE, is_presentation_content_type,
};

/// Pure, zero-I/O PresentationML (`.pptx`) [`OfficeEngine`] implementation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlidesEngine;

impl SlidesEngine {
    /// Creates a new stateless [`SlidesEngine`] instance.
    pub const fn new() -> Self {
        Self
    }
}

impl OfficeEngine for SlidesEngine {
    type EditOp = SlideEditOp;
    type Projection = DeckProjection;
    type Error = SlidesError;

    fn format_id(&self) -> &'static str {
        "pptx"
    }

    fn import(
        &self,
        package_bytes: &[u8],
        assets: &mut dyn AssetStore,
    ) -> Result<LoroDoc, Self::Error> {
        import::import_pptx(package_bytes, assets)
    }

    fn export(&self, doc: &LoroDoc, assets: &dyn AssetStore) -> Result<Vec<u8>, Self::Error> {
        export::export_pptx(doc, assets)
    }

    fn apply_edit(
        &self,
        doc: &LoroDoc,
        op: &Self::EditOp,
        assets: &mut dyn AssetStore,
    ) -> Result<EditSummary, Self::Error> {
        edit::apply_slide_edit(doc, op, assets)
    }

    fn project(&self, doc: &LoroDoc) -> Result<Self::Projection, Self::Error> {
        project::project_deck(doc)
    }
}
