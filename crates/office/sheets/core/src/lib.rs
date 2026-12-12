//! Pure-Rust, zero-I/O, wasm32-safe SpreadsheetML (`.xlsx`) format engine built on
//! [`opc_core`] and [`loro::LoroDoc`].
//!
//! `sheets_core` implements [`opc_core::OfficeEngine`] with:
//!
//! - Lossless `.xlsx` ↔ `LoroDoc` import/export using worksheet-level, workbook-level,
//!   and `.rels`-level [`opc_core::RawGuard`] passthrough.
//! - Binary media, printer settings, VBA macro, and OLE offloading through
//!   [`opc_core::AssetStore`] with SHA-256 + byte-length verification and zero binary or
//!   base64 payloads in Loro.
//! - Cell-level collaborative editing via per-sheet CRDT cell maps storing typed
//!   [`CellValue`]s, cached formula results, and preserved style indices.
//! - Typed [`SheetEditOp`] mutations and deterministic [`WorkbookProjection`] read views.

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

pub use edit::SheetEditOp;
pub use error::SheetsError;
pub use project::{SheetProjection, WorkbookProjection};
pub use types::{
    ADDIN_MACRO_CONTENT_TYPE, CALC_CHAIN_CONTENT_TYPE, CALC_CHAIN_REL_TYPE,
    CALC_CHAIN_REL_TYPE_STRICT, CachedValue, CellRef, CellValue, MAX_EXCEL_COL, MAX_EXCEL_ROW,
    MAX_OOXML_SHEET_ID, MAX_SHEET_NAME_CHARS, MC_NS, MIN_OOXML_SHEET_ID, REL_NS, REL_NS_STRICT,
    SHARED_STRINGS_REL_TYPE, SHARED_STRINGS_REL_TYPE_STRICT, SML_NS, SML_NS_STRICT,
    STYLES_REL_TYPE, STYLES_REL_TYPE_STRICT, SheetId, SheetName, TEMPLATE_CONTENT_TYPE,
    TEMPLATE_MACRO_CONTENT_TYPE, WORKBOOK_CONTENT_TYPE, WORKBOOK_MACRO_CONTENT_TYPE,
    WORKSHEET_CONTENT_TYPE, WORKSHEET_REL_TYPE, WORKSHEET_REL_TYPE_STRICT, is_calc_chain_rel_type,
    is_shared_strings_rel_type, is_workbook_content_type, is_worksheet_rel_type,
};

/// Pure, zero-I/O SpreadsheetML (`.xlsx`) [`OfficeEngine`] implementation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SheetsEngine;

impl SheetsEngine {
    /// Creates a new stateless [`SheetsEngine`] instance.
    pub const fn new() -> Self {
        Self
    }
}

impl OfficeEngine for SheetsEngine {
    type EditOp = SheetEditOp;
    type Projection = WorkbookProjection;
    type Error = SheetsError;

    fn format_id(&self) -> &'static str {
        "xlsx"
    }

    fn import(
        &self,
        package_bytes: &[u8],
        assets: &mut dyn AssetStore,
    ) -> Result<LoroDoc, Self::Error> {
        import::import_xlsx(package_bytes, assets)
    }

    fn export(&self, doc: &LoroDoc, assets: &dyn AssetStore) -> Result<Vec<u8>, Self::Error> {
        export::export_xlsx(doc, assets)
    }

    fn apply_edit(
        &self,
        doc: &LoroDoc,
        op: &Self::EditOp,
        assets: &mut dyn AssetStore,
    ) -> Result<EditSummary, Self::Error> {
        edit::apply_sheet_edit(doc, op, assets)
    }

    fn project(&self, doc: &LoroDoc) -> Result<Self::Projection, Self::Error> {
        project::project_workbook(doc)
    }
}
