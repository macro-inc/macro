//! Supported Office Open XML formats, canonical MIME types, extensions, and unified schema
//! detection for `.docx`, `.pptx`, `.xlsx`, and `.xlsm`.

use std::fmt;

use loro::{LoroDoc, LoroValue, ValueOrContainer};
use model_file_type::FileType;
use opc_core::ContentType;

/// Canonical OOXML MIME type for `.docx` WordprocessingML documents.
pub const WORD_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

/// Canonical OOXML MIME type for `.pptx` PresentationML decks.
pub const SLIDES_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presentation";

/// Canonical OOXML MIME type for `.xlsx` SpreadsheetML workbooks.
pub const SHEETS_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// Canonical OOXML MIME type for macro-enabled `.xlsm` SpreadsheetML workbooks.
pub const SHEETS_MACRO_CONTENT_TYPE: &str = "application/vnd.ms-excel.sheet.macroEnabled.12";

/// Closed set of Office Open XML formats handled by [`crate::OfficeDocumentRuntime`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OfficeFormat {
    /// WordprocessingML (`.docx`).
    Word,
    /// PresentationML (`.pptx`).
    Slides,
    /// SpreadsheetML (`.xlsx` and macro-enabled `.xlsm`).
    Sheets,
}

impl OfficeFormat {
    /// Maps a [`FileType`] to its [`OfficeFormat`], returning `None` for non-Office types.
    pub fn from_file_type(file_type: FileType) -> Option<Self> {
        match file_type {
            FileType::Docx => Some(Self::Word),
            FileType::Pptx => Some(Self::Slides),
            FileType::Xlsx | FileType::Xlsm => Some(Self::Sheets),
            _ => None,
        }
    }

    /// Parses a stored file type string (`"docx"`, `"pptx"`, `"xlsx"`, `"xlsm"`,
    /// case-insensitive, with an optional single leading dot) into an [`OfficeFormat`].
    pub fn from_file_type_str(raw: &str) -> Option<Self> {
        let normalized = raw.strip_prefix('.').unwrap_or(raw);
        if normalized.eq_ignore_ascii_case("docx") {
            Some(Self::Word)
        } else if normalized.eq_ignore_ascii_case("pptx") {
            Some(Self::Slides)
        } else if normalized.eq_ignore_ascii_case("xlsx") || normalized.eq_ignore_ascii_case("xlsm")
        {
            Some(Self::Sheets)
        } else {
            None
        }
    }

    /// Returns the default Macro [`FileType`] corresponding to this format.
    pub fn file_type(self) -> FileType {
        match self {
            Self::Word => FileType::Docx,
            Self::Slides => FileType::Pptx,
            Self::Sheets => FileType::Xlsx,
        }
    }

    /// Returns the canonical OOXML [`ContentType`] for this format.
    pub fn content_type(self) -> ContentType {
        let raw = match self {
            Self::Word => WORD_CONTENT_TYPE,
            Self::Slides => SLIDES_CONTENT_TYPE,
            Self::Sheets => SHEETS_CONTENT_TYPE,
        };
        ContentType::parse(raw).expect("canonical Office MIME constant must be valid")
    }

    /// Returns the canonical export [`ContentType`], preserving macro-enabled `.xlsm` when
    /// `stored_file_type` indicates an `.xlsm` workbook.
    pub fn export_content_type_for_file_type(self, stored_file_type: Option<&str>) -> ContentType {
        if self == Self::Sheets && is_xlsm_file_type_str(stored_file_type) {
            return ContentType::parse(SHEETS_MACRO_CONTENT_TYPE)
                .expect("canonical XLSM MIME constant must be valid");
        }
        self.content_type()
    }

    /// Returns the default lowercase file extension without a leading dot (`"docx"`, `"pptx"`,
    /// `"xlsx"`).
    pub fn extension(self) -> &'static str {
        match self {
            Self::Word => "docx",
            Self::Slides => "pptx",
            Self::Sheets => "xlsx",
        }
    }

    /// Returns the export file extension without a leading dot, preserving `"xlsm"` for
    /// macro-enabled workbooks.
    pub fn export_extension_for_file_type(self, stored_file_type: Option<&str>) -> &'static str {
        if self == Self::Sheets && is_xlsm_file_type_str(stored_file_type) {
            return "xlsm";
        }
        self.extension()
    }

    /// Root metadata `LoroMap` name written by the unified `crates/office` engine for this format.
    pub fn unified_meta_container(self) -> &'static str {
        match self {
            Self::Word => word_core::schema::META_CONTAINER,
            Self::Slides => pptx_engine::collab::container::META,
            Self::Sheets => sheets_core::schema::META_CONTAINER,
        }
    }
}

impl fmt::Display for OfficeFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.extension())
    }
}

/// Returns `true` when `doc` contains the canonical unified `office_runtime` schema for `format`:
///
/// - `Word`: `docxMeta.formatVersion == 3`, non-empty `wordParts`, and zero legacy `b64:` entries.
/// - `Slides`: `pptxMeta.format == "3"`, non-empty `pptxParts`, and zero legacy `b64:` entries.
/// - `Sheets`: `sheetsMeta` with a positive `schema_version` and non-empty `main_part`.
pub fn has_unified_office_schema(format: OfficeFormat, doc: &LoroDoc) -> bool {
    match format {
        OfficeFormat::Word => word_core::schema::is_unified_v3_word_doc(doc),
        OfficeFormat::Slides => pptx_engine::collab::loro::is_current(doc),
        OfficeFormat::Sheets => {
            let meta = doc.get_map(format.unified_meta_container());
            let has_version = matches!(
                meta.get("schema_version"),
                Some(ValueOrContainer::Value(LoroValue::I64(version))) if version >= 1
            );
            let has_main_part = matches!(
                meta.get("main_part"),
                Some(ValueOrContainer::Value(LoroValue::String(main_part))) if !main_part.is_empty()
            );
            has_version && has_main_part
        }
    }
}

fn is_xlsm_file_type_str(raw: Option<&str>) -> bool {
    raw.map(|s| s.strip_prefix('.').unwrap_or(s))
        .is_some_and(|s| s.eq_ignore_ascii_case("xlsm"))
}

#[cfg(test)]
mod test;
