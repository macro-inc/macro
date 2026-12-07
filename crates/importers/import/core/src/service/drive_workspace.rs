//! Google Drive planning and writes. Deterministic: there is no decision
//! model; My Drive's folders become folders, Docs become markdown documents,
//! and files (with Sheets and Slides exported) become file documents. What
//! Macro cannot hold is skipped with a typed loss. The shared workspace
//! engine owns jobs, leases, approval, cancellation, adoption and session
//! notifications.

use std::collections::{HashMap, HashSet};

use connectors_core::service::McpConnectionsService;
use import_drive_core::{DriveError, ExportFormat, Inventory, Item, ItemKind};
use import_notion_core::ports::NotionConnections;
use macro_user_id::user_id::MacroUserIdStr;
use model_file_type::FileType;
use serde::{Deserialize, Serialize};
use strum::IntoEnumIterator;
use tracing::Instrument;
use unicode_segmentation::UnicodeSegmentation as _;
use uuid::Uuid;

use super::ImportServiceImpl;
use super::workspace::run::JobControl;
use crate::models::{
    DriveLoss, DriveLossCount, DriveReport, ImportEntity, ImportKind, ImportStatus, NotionDecision,
    NotionPlanItem, ScanCounts, WrittenKind, WrittenObject,
};
use crate::ports::{
    CanonicalImportRepo, DriveImportWriter, DriveTarget, EntityCreator, ImportError, ImportRepo,
    ImportVisibility, NotionPlanRepo, NotionRunRepo, PlanRow, PrivateFilingRefused, Result,
    SlackWorkspaceSource, SourceDates, WorkspaceWriter, WrittenObjects,
};

mod plan;
mod report;
mod write;

pub(in crate::service) use plan::without_embedded_images;
pub(in crate::service) use report::report;
#[cfg(test)]
#[cfg(not(any(test, feature = "test-utils")))]
pub(in crate::service) use write::COPY_NOT_RECORDED;
#[cfg(any(test, feature = "test-utils"))]
pub use write::COPY_NOT_RECORDED;

#[cfg(test)]
mod test;

/// The largest file an import downloads. Bigger files are a typed loss.
/// Time no longer bounds it: the connector service's proxy streams a
/// download with no overall deadline (only a 5-minute wait between chunks),
/// so even a slow Drive finishes. Memory does: a download is read whole
/// (`ApiConnectionsService::call_bytes` stops at this limit), hashed and
/// held while it is stored, one file at a time per import, so this caps
/// what one import holds. 50 MB also matches the largest file Macro's
/// spreadsheet and slide uploads take.
pub(in crate::service) const FILE_LIMIT: u64 = 50 * 1024 * 1024;
/// Google exports a Doc, Sheet or Slides deck only up to 10 MB; a longer
/// export is refused as too large.
pub const EXPORT_LIMIT: u64 = 10 * 1024 * 1024;
/// The folder My Drive's top-level items are filed under.
const ROOT_TITLE: &str = "Google Drive";
/// Said once per plan: what a Drive import never brings over.
const NOT_IMPORTED: &str = "Comments, suggestions, version history, sharing settings and images inside Docs stay in Google Drive; shared drives and files only shared with you are not imported.";

/// What one planned Drive item becomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(in crate::service) enum DriveObject {
    /// A folder.
    Folder,
    /// A Doc, exported to markdown.
    Document,
    /// A file document of `file_type`: an upload downloaded as it is, or a
    /// Sheet or Slides deck exported.
    File {
        /// The Macro file type.
        file_type: FileType,
        /// The export, for Sheets and Slides.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        export: Option<ExportFormat>,
        /// Bytes, as Drive lists them (uploads only; an export's size is
        /// known only once it is made).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<u64>,
    },
    /// Not imported; the row's losses say why.
    Skipped,
}

/// Facts about the whole inventory a plan read, kept with the run that
/// planned it (`import_run.plan_summary`), so the current review always has
/// them however many rows are finished, and a new plan starts without them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::service) struct PlanSummary {
    /// Items the account sees outside My Drive.
    pub outside_my_drive: u32,
    /// Items of this inventory already in Macro from an earlier import.
    #[serde(default)]
    pub already_imported: u32,
}

/// A Drive ledger row's metadata. `title`, `url`, `plan` and `warnings` are
/// the shared report's fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::service) struct DriveMeta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// The Macro name, cut to what Macro takes.
    pub title: String,
    /// Drive's own name, when the Macro name had to be cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_title: Option<String>,
    pub url: Option<String>,
    pub plan: NotionPlanItem,
    pub object: DriveObject,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub losses: Vec<DriveLoss>,
}

/// The ledger entity type each kind becomes.
fn entity_type(kind: ImportKind) -> &'static str {
    match kind {
        ImportKind::DriveFolder => "project",
        ImportKind::DriveDocument => "md",
        _ => "document",
    }
}

/// The document or file id a row writes: derived from the ledger row, so a
/// repeat after a crash finds the one already made.
fn document_id(row: Uuid) -> Uuid {
    Uuid::new_v5(&row, b"drive-document")
}

const NOT_AVAILABLE: ImportError =
    ImportError::NotReady("Google Drive imports are not available here.");

impl<R, S, C, W, N> ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    S::Tools: crate::service::ImportMcpTools<ImportServiceImpl<R, S, C, W, N>>,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    /// Refuse before a run starts when Drive imports are not wired here or
    /// the user has not connected Google Drive, so neither leaves a failed
    /// import.
    pub(super) async fn check_drive_ready(&self, user: &MacroUserIdStr<'static>) -> Result<()> {
        self.check_rolled_out(user).await?;
        let drive = self.drive.as_ref().ok_or(NOT_AVAILABLE)?;
        if !drive.reader.connected(user).await? {
            return Err(DriveError::NotConnected.into());
        }
        Ok(())
    }
}
