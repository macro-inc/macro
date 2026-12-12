//! Unified domain request and response models for [`crate::OfficeDocumentRuntime`].

use std::fmt;

use opc_core::{ContentType, EditSummary};

use crate::format::OfficeFormat;

/// Outcome of [`crate::OfficeDocumentRuntime::ensure_upgraded`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpgradeOutcome {
    /// The collaborative room already existed and document metadata already pointed to
    /// `SyncService`, or a concurrent opener completed the upgrade first.
    AlreadySynced,
    /// The collaborative room already existed, and document metadata was reconciled to
    /// `DocumentContent::ready(DocumentContentLocation::SyncService)`.
    MetadataReconciled,
    /// The immutable v0 legacy archive was imported into a fresh collaborative room and
    /// document metadata was updated to `SyncService`.
    Upgraded {
        /// Office format that was upgraded.
        format: OfficeFormat,
        /// Number of unique binary asset blobs pre-staged before room initialization.
        staged_assets: usize,
    },
}

/// Full-parity Office file exported from the live collaborative room.
#[derive(Clone, PartialEq, Eq)]
pub struct ExportedOfficeFile {
    /// Exported Office format.
    pub format: OfficeFormat,
    /// Canonical OOXML MIME type for the exported package.
    pub content_type: ContentType,
    /// Exported `.docx`, `.pptx`, or `.xlsx` archive bytes.
    pub bytes: Vec<u8>,
    /// Opaque room version identifier when reported by the sync service.
    pub version: Option<String>,
}

impl fmt::Debug for ExportedOfficeFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExportedOfficeFile")
            .field("format", &self.format)
            .field("content_type", &self.content_type)
            .field("byte_len", &self.bytes.len())
            .field("version", &self.version)
            .finish()
    }
}

/// Deterministic live read projection across all supported Office formats.
#[derive(Clone, Debug, PartialEq)]
pub enum OfficeProjection {
    /// WordprocessingML (`.docx`) projection.
    Word(word_core::WordProjection),
    /// PresentationML (`.pptx`) deck projection.
    Slides(slides_core::DeckProjection),
    /// SpreadsheetML (`.xlsx`) workbook projection.
    Sheets(sheets_core::WorkbookProjection),
}

impl OfficeProjection {
    /// Returns the [`OfficeFormat`] of this projection.
    pub fn format(&self) -> OfficeFormat {
        match self {
            Self::Word(_) => OfficeFormat::Word,
            Self::Slides(_) => OfficeFormat::Slides,
            Self::Sheets(_) => OfficeFormat::Sheets,
        }
    }
}

/// Format-tagged atomic CRDT edit operation.
#[derive(Clone, Debug, PartialEq)]
pub enum OfficeEditOp {
    /// WordprocessingML (`.docx`) edit operation.
    Word(word_core::WordEditOp),
    /// PresentationML (`.pptx`) edit operation.
    Slides(slides_core::SlideEditOp),
    /// SpreadsheetML (`.xlsx`) edit operation.
    Sheets(sheets_core::SheetEditOp),
}

impl OfficeEditOp {
    /// Returns the [`OfficeFormat`] targeted by this edit operation.
    pub fn format(&self) -> OfficeFormat {
        match self {
            Self::Word(_) => OfficeFormat::Word,
            Self::Slides(_) => OfficeFormat::Slides,
            Self::Sheets(_) => OfficeFormat::Sheets,
        }
    }

    /// Extracts any inline binary media replacement payload carried by this edit operation so
    /// [`crate::OfficeDocumentRuntime::apply_office_edit`] can pre-stage it once before entering
    /// the optimistic-concurrency retry loop.
    pub fn embedded_media_upload(&self) -> Option<(Option<String>, ContentType, Vec<u8>)> {
        match self {
            Self::Word(word_core::WordEditOp::ReplaceMediaAsset {
                part_path,
                bytes,
                content_type,
            })
            | Self::Slides(slides_core::SlideEditOp::ReplaceMediaAsset {
                part_path,
                bytes,
                content_type,
            })
            | Self::Sheets(sheets_core::SheetEditOp::ReplaceMediaAsset {
                part_path,
                bytes,
                content_type,
            }) => Some((
                Some(part_path.as_str().to_owned()),
                content_type.clone(),
                bytes.clone(),
            )),
            _ => None,
        }
    }
}

/// Summary of an edit operation committed to a live collaborative Office room.
#[derive(Clone, PartialEq, Eq)]
pub struct AppliedOfficeEdit {
    /// Format of the edited Office document.
    pub format: OfficeFormat,
    /// Parts touched and resulting Loro version summary from the format engine.
    pub summary: EditSummary,
    /// Encoded Loro version vector returned by the sync service after applying the update.
    pub revision: Vec<u8>,
}

impl fmt::Debug for AppliedOfficeEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppliedOfficeEdit")
            .field("format", &self.format)
            .field("summary", &self.summary)
            .field("revision_len", &self.revision.len())
            .finish()
    }
}
