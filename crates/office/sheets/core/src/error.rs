//! Error types for the pure-Rust SpreadsheetML (`sheets_core`) engine.

use opc_core::{OpcError, PartPath, ValidationError};

use crate::types::{SheetId, SheetName};

/// Errors returned by [`crate::SheetsEngine`] import, export, edit, and projection operations.
#[derive(Debug, thiserror::Error)]
pub enum SheetsError {
    /// Underlying OPC container, relationship, content-type, or asset store failure.
    #[error(transparent)]
    Opc(#[from] OpcError),

    /// Value validation failed while parsing an identifier, sheet name, cell reference, or OPC primitive.
    #[error(transparent)]
    Validation(#[from] ValidationError),

    /// Underlying Loro CRDT container operation failed.
    #[error("loro CRDT error: {0}")]
    Loro(String),

    /// The package's main `officeDocument` part is not a SpreadsheetML workbook.
    #[error(
        "package main part {part} is not a SpreadsheetML workbook (content type: {content_type:?})"
    )]
    NotWorkbook {
        /// Canonical path of the resolved main document part.
        part: PartPath,
        /// Content type recorded in `[Content_Types].xml`, if any.
        content_type: Option<String>,
    },

    /// SpreadsheetML XML parsing or structural rewriting failed.
    #[error("malformed SpreadsheetML XML in {part}: {message}")]
    Xml {
        /// Part where XML processing failed.
        part: String,
        /// Diagnostic description.
        message: String,
    },

    /// Referenced sheet does not exist in the workbook.
    #[error("sheet not found: {0}")]
    SheetNotFound(SheetId),

    /// Referenced sheet is not an editable worksheet (for example a chartsheet).
    #[error("sheet {0} is not a worksheet and cannot hold cell values")]
    NotAWorksheet(SheetId),

    /// Attempted to create a sheet using an identifier already in use.
    #[error("duplicate sheet id: {0}")]
    DuplicateSheetId(SheetId),

    /// Attempted to add or rename a sheet to a name colliding case-insensitively with another sheet.
    #[error("duplicate sheet name: {0}")]
    DuplicateSheetName(SheetName),

    /// Attempted to delete the last remaining sheet in a workbook (forbidden by ECMA-376).
    #[error("cannot delete the last remaining sheet `{0}`")]
    CannotDeleteLastSheet(SheetId),

    /// Referenced sheet position is out of bounds for the current workbook sheet count.
    #[error("sheet index {index} out of bounds for workbook of {len} sheets")]
    SheetIndexOutOfBounds {
        /// Requested target index.
        index: usize,
        /// Current number of live sheets in the workbook.
        len: usize,
    },

    /// Numeric cell or cached formula value was `NaN` or infinite.
    #[error("non-finite numeric cell value is not permitted in SpreadsheetML: {0}")]
    NonFiniteNumber(f64),

    /// Referenced binary asset part does not exist in the workbook.
    #[error("binary asset part not found: {0}")]
    AssetNotFound(PartPath),

    /// CRDT document state is missing required containers/fields or contains invalid JSON.
    #[error("corrupt sheets CRDT state: {0}")]
    CorruptState(String),
}
