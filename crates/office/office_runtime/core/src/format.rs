//! Supported Office Open XML formats and their canonical MIME types and extensions.

use std::fmt;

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

/// Closed set of Office Open XML formats handled by [`crate::OfficeDocumentRuntime`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OfficeFormat {
    /// WordprocessingML (`.docx`).
    Word,
    /// PresentationML (`.pptx`).
    Slides,
    /// SpreadsheetML (`.xlsx`).
    Sheets,
}

impl OfficeFormat {
    /// Maps a [`FileType`] to its [`OfficeFormat`], returning `None` for non-Office types.
    pub fn from_file_type(file_type: FileType) -> Option<Self> {
        match file_type {
            FileType::Docx => Some(Self::Word),
            FileType::Pptx => Some(Self::Slides),
            FileType::Xlsx => Some(Self::Sheets),
            _ => None,
        }
    }

    /// Parses a stored file type string (`"docx"`, `"pptx"`, `"xlsx"`, case-insensitive, with
    /// an optional single leading dot) into an [`OfficeFormat`].
    pub fn from_file_type_str(raw: &str) -> Option<Self> {
        let normalized = raw.strip_prefix('.').unwrap_or(raw);
        if normalized.eq_ignore_ascii_case("docx") {
            Some(Self::Word)
        } else if normalized.eq_ignore_ascii_case("pptx") {
            Some(Self::Slides)
        } else if normalized.eq_ignore_ascii_case("xlsx") {
            Some(Self::Sheets)
        } else {
            None
        }
    }

    /// Returns the Macro [`FileType`] corresponding to this format.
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

    /// Returns the lowercase file extension without a leading dot (`"docx"`, `"pptx"`, `"xlsx"`).
    pub fn extension(self) -> &'static str {
        match self {
            Self::Word => "docx",
            Self::Slides => "pptx",
            Self::Sheets => "xlsx",
        }
    }
}

impl fmt::Display for OfficeFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.extension())
    }
}

#[cfg(test)]
mod test;
