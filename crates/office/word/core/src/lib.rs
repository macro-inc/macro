//! Pure-Rust, zero-I/O, wasm32-safe WordprocessingML (`.docx`) and Markdown format engine
//! delegating canonical `.docx` ↔ `LoroDoc` state to [`docx_engine::collab`] v3 + `opcAssets`.
//!
//! `word_core` implements [`opc_core::OfficeEngine`] with:
//!
//! - Canonical `docx_engine::collab` v3 Loro schema (`docxMeta` `formatVersion = 3`,
//!   `wordParts`, `wordTypes`, `wordRels`, `wordBlocks`, `opcAssets`) shared across backend
//!   `office_runtime`, browser `block-write`, and AI Word editing tools.
//! - Unified Word + Markdown [`LexicalDocument`] model (`from_markdown`, `to_markdown`,
//!   `to_lexical_json`, and [`WordEngine::from_markdown`]) using Lexical's exact inline
//!   [`TextFormatMask`] bitflags.
//! - Lossless `.docx` ↔ `LoroDoc` import/export using [`opc_core::RawGuard`] passthrough.
//! - Binary media, embedded font, and OLE offloading through [`opc_core::AssetStore`]
//!   with SHA-256 + byte-length verification and zero binary/base64 payloads in Loro.
//! - Character-level collaborative editing via per-block [`loro::LoroText`] containers
//!   in `wordBlocks` with fractional block ordering.
//! - Typed [`WordEditOp`] mutations and deterministic [`WordProjection`] read views.

#![deny(missing_docs)]

pub mod edit;
pub mod error;
pub mod export;
pub mod import;
pub mod lexical;
pub mod project;
pub mod schema;
pub mod types;

use loro::LoroDoc;
use opc_core::{AssetStore, EditSummary, OfficeEngine};

pub use edit::WordEditOp;
pub use error::WordError;
pub use lexical::{LexicalBlock, LexicalDocument, LexicalTextRun};
pub use project::{WordBlockProjection, WordProjection};
pub use types::{
    BlockId, DML_NS, DML_NS_STRICT, DOCUMENT_CONTENT_TYPE, DOCUMENT_MACRO_CONTENT_TYPE,
    HYPERLINK_REL_TYPE, HYPERLINK_REL_TYPE_STRICT, HeadingLevel, IMAGE_REL_TYPE, MC_NS,
    NUMBERING_CONTENT_TYPE, NUMBERING_REL_TYPE, NUMBERING_REL_TYPE_STRICT, REL_NS, REL_NS_STRICT,
    STYLES_CONTENT_TYPE, STYLES_REL_TYPE, STYLES_REL_TYPE_STRICT, TEMPLATE_CONTENT_TYPE,
    TEMPLATE_MACRO_CONTENT_TYPE, TextFormatMask, VML_NS, WML_NS, WML_NS_STRICT, WP_NS,
    WP_NS_STRICT, is_word_content_type,
};

/// Pure, zero-I/O WordprocessingML (`.docx`) + unified Lexical [`OfficeEngine`] implementation
/// delegating canonical `.docx` storage and serialization to `docx_engine::collab` v3.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WordEngine;

impl WordEngine {
    /// Creates a new stateless [`WordEngine`] instance.
    pub const fn new() -> Self {
        Self
    }

    /// Creates a valid `.docx`-exportable [`LoroDoc`] directly from CommonMark / GFM Markdown
    /// via the unified [`LexicalDocument`] model.
    pub fn from_markdown(md: &str) -> Result<LoroDoc, WordError> {
        import::import_markdown(md)
    }
}

impl OfficeEngine for WordEngine {
    type EditOp = WordEditOp;
    type Projection = WordProjection;
    type Error = WordError;

    fn format_id(&self) -> &'static str {
        "docx"
    }

    fn import(
        &self,
        package_bytes: &[u8],
        assets: &mut dyn AssetStore,
    ) -> Result<LoroDoc, Self::Error> {
        import::import_docx(package_bytes, assets)
    }

    fn export(&self, doc: &LoroDoc, assets: &dyn AssetStore) -> Result<Vec<u8>, Self::Error> {
        export::export_docx(doc, assets)
    }

    fn apply_edit(
        &self,
        doc: &LoroDoc,
        op: &Self::EditOp,
        assets: &mut dyn AssetStore,
    ) -> Result<EditSummary, Self::Error> {
        edit::apply_word_edit(doc, op, assets)
    }

    fn project(&self, doc: &LoroDoc) -> Result<Self::Projection, Self::Error> {
        project::project_word(doc)
    }
}
