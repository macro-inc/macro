//! Google Drive planning and writes. Deterministic: there is no decision
//! model; My Drive's folders become folders, Docs become markdown documents,
//! and files (with Sheets and Slides exported) become file documents. What
//! Macro cannot hold is skipped with a typed loss. The shared workspace
//! engine owns jobs, leases, approval, cancellation, adoption and session
//! notifications.

use std::collections::{HashMap, HashSet};

use connectors::McpConnectionsService;
use import_drive::domain::{DriveError, ExportFormat, Inventory, Item, ItemKind};
use import_notion::domain::ports::NotionConnections;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use strum::IntoEnumIterator;
use tracing::Instrument;
use uuid::Uuid;

use super::ImportServiceImpl;
use super::workspace::run::JobControl;
use crate::domain::models::{
    DriveLoss, DriveLossCount, DriveReport, ImportEntity, ImportKind, ImportSource, ImportStatus,
    NotionDecision, NotionPlanItem, ScanCounts, WrittenKind, WrittenObject,
};
use crate::domain::ports::{
    CanonicalImportRepo, DriveImportWriter, EntityCreator, ImportError, ImportRepo,
    ImportVisibility, NotionPlanRepo, NotionRunRepo, PlanRow, Result, SlackWorkspaceSource,
    SourceDates, WorkspaceWriter, WrittenObjects,
};

#[cfg(test)]
mod test;

/// The largest file an import downloads. Bigger files are a typed loss:
/// Pipedream's proxy answers within 30 seconds, and a download is held in
/// memory while it is stored.
pub(in crate::domain::service) const FILE_LIMIT: u64 = 50 * 1024 * 1024;
/// Longest title kept for a row.
const TITLE_CHARS: usize = 255;
/// The folder My Drive's top-level items are filed under.
const ROOT_TITLE: &str = "Google Drive";
/// Said once per plan: what a Drive import never brings over.
const NOT_IMPORTED: &str = "Comments, suggestions, version history, sharing settings and images inside Docs stay in Google Drive; shared drives and files only shared with you are not imported.";

/// What one planned Drive item becomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(in crate::domain::service) enum DriveObject {
    /// A folder.
    Folder,
    /// A Doc, exported to markdown.
    Document,
    /// A file document of `file_type`: an upload downloaded as it is, or a
    /// Sheet or Slides deck exported.
    File {
        /// The Macro file type (an extension).
        file_type: String,
        /// The export, for Sheets and Slides.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        export: Option<ExportFormat>,
        /// Bytes, as Drive lists them (uploads only).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<u64>,
    },
    /// Not imported; the row's losses say why.
    Skipped,
}

/// Facts about the whole plan, kept on its first row.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::domain::service) struct PlanSummary {
    /// Items the account sees outside My Drive.
    pub outside_my_drive: u32,
}

/// A Drive ledger row's metadata. `title`, `url`, `plan` and `warnings` are
/// the shared report's fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::domain::service) struct DriveMeta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub title: String,
    pub url: Option<String>,
    pub plan: NotionPlanItem,
    pub object: DriveObject,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub losses: Vec<DriveLoss>,
    /// Named apart from the shared report's text `summary`.
    #[serde(
        default,
        rename = "driveSummary",
        skip_serializing_if = "Option::is_none"
    )]
    pub summary: Option<PlanSummary>,
}

/// Kinds in write order: folders before what is filed in them.
const WRITE_ORDER: [ImportKind; 3] = [
    ImportKind::DriveFolder,
    ImportKind::DriveDocument,
    ImportKind::DriveFile,
];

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
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    /// Refuse before a run starts when Drive imports are not wired here or
    /// the user has not connected Google Drive, so neither leaves a failed
    /// import.
    pub(super) async fn check_drive_ready(&self, user: &MacroUserIdStr<'static>) -> Result<()> {
        self.check_rolled_out(user, ImportSource::GoogleDrive)
            .await?;
        let drive = self.drive.as_ref().ok_or(NOT_AVAILABLE)?;
        if !drive.reader.connected(user).await? {
            return Err(DriveError::NotConnected.into());
        }
        Ok(())
    }

    /// Refuse while `source`'s import is not rolled out to the user. Drive
    /// checks it before a plan or write starts and again before either reads
    /// Drive, so a run adopted after the flag went off reads nothing.
    pub(super) async fn check_rolled_out(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
    ) -> Result<()> {
        if self.rollout.enabled_for(user, source).await {
            Ok(())
        } else {
            Err(ImportError::NotRolledOut(source))
        }
    }

    #[tracing::instrument(name = "import.drive.plan", skip_all, fields(items, rows), err)]
    pub(super) async fn plan_drive(
        &self,
        user: &MacroUserIdStr<'static>,
        control: &JobControl,
    ) -> Result<()> {
        self.check_rolled_out(user, ImportSource::GoogleDrive)
            .await?;
        let drive = self.drive.clone().ok_or(NOT_AVAILABLE)?;
        let (counts, scanned) = tokio::sync::watch::channel(ScanCounts::default());
        let walk = async {
            let found = drive
                .reader
                .inventory(user, &|read| {
                    counts.send_replace(ScanCounts {
                        pages: u32::try_from(read.items).unwrap_or(u32::MAX),
                        data_sources: 0,
                    });
                })
                .await;
            drop(counts);
            found
        };
        let (found, ()) = tokio::join!(
            walk,
            super::workspace::scan::record_scan(&self.repo, user, scanned, self.workspace_source)
        );
        let found = found?;
        if control.reason().is_some() {
            return Ok(());
        }
        let rows = rows(&found, drive.writer.as_ref())?;
        let span = tracing::Span::current();
        span.record("items", found.items.len());
        span.record("rows", rows.len());
        super::lifecycle::replace_plan(
            &self.repo,
            self.creator.as_ref(),
            user,
            self.workspace_source,
            &rows,
        )
        .instrument(tracing::info_span!("import.drive.plan.stage"))
        .await?;
        self.notify(user).await;
        Ok(())
    }

    #[tracing::instrument(name = "import.drive.write", skip_all, fields(%review, written, failed), err)]
    pub(super) async fn write_drive(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
        control: &JobControl,
    ) -> Result<usize> {
        self.check_rolled_out(user, ImportSource::GoogleDrive)
            .await?;
        let drive = self.drive.clone().ok_or(NOT_AVAILABLE)?;
        let rows = self
            .repo
            .list(user, Some(self.workspace_source), None)
            .await?;
        let todo: Vec<&ImportEntity> = rows
            .iter()
            .filter(|row| {
                row.user_id == user.as_ref()
                    && row.review_id == Some(review)
                    && row.status == ImportStatus::Importing
            })
            .collect();
        let ids: Vec<Uuid> = todo.iter().map(|row| row.id).collect();
        // Folders a stopped write already made, read once for the whole write.
        let mut earlier: HashMap<Uuid, Uuid> = self
            .repo
            .written(user, &ids)
            .await?
            .into_iter()
            .filter(|object| object.kind == WrittenKind::Folder)
            .map(|object| (object.import_id, object.macro_id))
            .collect();
        // Folders already in Macro, by Drive id; each phase adds its own.
        let mut folders: HashMap<String, Uuid> = rows
            .iter()
            .filter(|row| {
                row.user_id == user.as_ref()
                    && row.kind == ImportKind::DriveFolder
                    && row.status == ImportStatus::Imported
            })
            .filter_map(|row| {
                Some((
                    row.foreign_id.clone(),
                    row.entity_id.as_deref()?.parse().ok()?,
                ))
            })
            .collect();
        let parents: HashMap<Uuid, String> = rows
            .iter()
            .filter_map(|row| {
                let parent = row.parent_id?;
                let parent = rows.iter().find(|other| other.id == parent)?;
                Some((row.id, parent.foreign_id.clone()))
            })
            .collect();
        let mut failed = 0;
        let mut written = 0;
        for kind in WRITE_ORDER {
            let span = tracing::info_span!(
                "import.drive.write.phase",
                kind = kind.as_ref(),
                objects = tracing::field::Empty,
                written = tracing::field::Empty,
                failed = tracing::field::Empty
            );
            let phase = async {
                let objects: Vec<&ImportEntity> = todo
                    .iter()
                    .copied()
                    .filter(|row| row.kind == kind)
                    .collect();
                tracing::Span::current().record("objects", objects.len());
                let mut phase_failed = 0;
                let mut phase_written = 0;
                for row in objects {
                    if control.reason().is_some() {
                        return Ok::<_, ImportError>(phase_failed);
                    }
                    // Filed in its folder when that folder is in Macro; at
                    // the top otherwise (the owner left the folder out).
                    let folder = parents
                        .get(&row.id)
                        .and_then(|parent| folders.get(parent))
                        .copied();
                    let result = self
                        .write_drive_item(user, row, folder, &mut earlier, &drive)
                        .await;
                    match result {
                        Ok(Some(id)) => {
                            written += 1;
                            phase_written += 1;
                            if row.kind == ImportKind::DriveFolder {
                                folders.insert(row.foreign_id.clone(), id);
                            }
                        }
                        Ok(None) => {}
                        // Cut short by shutdown: the row stays importing for
                        // the process that adopts the run.
                        Err(_) if control.handed_over() => return Ok(phase_failed),
                        Err(error) => {
                            phase_failed += 1;
                            self.repo
                                .mark_import_failed(user, row.id, &write_failure(&error))
                                .await?;
                        }
                    }
                    self.notify(user).await;
                }
                tracing::Span::current().record("failed", phase_failed);
                tracing::Span::current().record("written", phase_written);
                Ok(phase_failed)
            };
            failed += phase.instrument(span).await?;
            if control.reason().is_some() {
                break;
            }
        }
        let span = tracing::Span::current();
        span.record("written", written);
        span.record("failed", failed);
        Ok(failed)
    }

    /// Write one item and mark its row imported. `None` when its row left
    /// importing meanwhile, so nothing is filed under it.
    async fn write_drive_item(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        folder: Option<Uuid>,
        earlier: &mut HashMap<Uuid, Uuid>,
        drive: &super::DriveImport,
    ) -> Result<Option<Uuid>> {
        let meta: DriveMeta = serde_json::from_value(row.metadata.clone())?;
        let file = import_drive::domain::FileId::try_from(row.foreign_id.clone())?;
        let dates = match (meta.created, meta.modified) {
            (Some(created), Some(modified)) => Some(SourceDates {
                created,
                last_edited: modified,
            }),
            _ => None,
        };
        let visibility = ImportVisibility::Personal;
        let id = match &meta.object {
            DriveObject::Folder => match earlier.get(&row.id).copied() {
                // A folder made before a crash is reused, never made again.
                Some(id) => id,
                None => {
                    let id = drive
                        .writer
                        .create_folder(user, &meta.title, folder, visibility)
                        .await?;
                    self.repo
                        .record_written(
                            user,
                            &[WrittenObject::own(row.id, WrittenKind::Folder, id)],
                        )
                        .await?;
                    earlier.insert(row.id, id);
                    id
                }
            },
            DriveObject::Document => {
                let exported = drive
                    .reader
                    .export(user, &file, ExportFormat::Markdown)
                    .await?;
                let markdown = without_embedded_images(&String::from_utf8_lossy(&exported));
                drive
                    .writer
                    .create_markdown(
                        user,
                        document_id(row.id),
                        &meta.title,
                        &markdown,
                        folder,
                        dates,
                        visibility,
                    )
                    .await?
            }
            DriveObject::File {
                file_type, export, ..
            } => {
                let bytes = match export {
                    Some(format) => drive.reader.export(user, &file, *format).await?,
                    None => drive.reader.download(user, &file, FILE_LIMIT).await?,
                };
                drive
                    .writer
                    .create_file(
                        user,
                        document_id(row.id),
                        &meta.title,
                        file_type,
                        bytes,
                        folder,
                        dates,
                        visibility,
                    )
                    .await?
            }
            DriveObject::Skipped => {
                return Err(ImportError::NotReady(
                    "This item cannot be imported; plan again to see why.",
                ));
            }
        };
        let marked = self
            .repo
            .mark_imported(user, row.id, &id.to_string(), entity_type(row.kind), None)
            .await?;
        Ok(marked.map(|_| id))
    }
}

/// What a failed row shows: Drive's typed refusals read as they are, any
/// other failure as the import's error.
fn write_failure(error: &ImportError) -> String {
    match error {
        ImportError::Drive(DriveError::ExportTooLarge) => {
            "Google Drive would not export this Doc because it is too large.".to_owned()
        }
        other => other.to_string(),
    }
}

fn title(value: &str) -> String {
    let value: String = value.trim().chars().take(TITLE_CHARS).collect();
    if value.is_empty() {
        "Untitled".to_owned()
    } else {
        value
    }
}

fn date(value: Option<&str>) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(value?)
        .ok()
        .map(|date| date.with_timezone(&chrono::Utc))
}

/// The item's page in Google Drive.
fn item_url(item: &Item) -> String {
    let id = item.id.as_str();
    match item.kind {
        ItemKind::Folder => format!("https://drive.google.com/drive/folders/{id}"),
        ItemKind::Document => format!("https://docs.google.com/document/d/{id}/edit"),
        ItemKind::Spreadsheet => format!("https://docs.google.com/spreadsheets/d/{id}/edit"),
        ItemKind::Presentation => format!("https://docs.google.com/presentation/d/{id}/edit"),
        ItemKind::Shortcut | ItemKind::OtherGoogle | ItemKind::File => {
            format!("https://drive.google.com/file/d/{id}/view")
        }
    }
}

fn plan_item(decision: NotionDecision, reason: Option<&str>, path: Vec<String>) -> NotionPlanItem {
    NotionPlanItem {
        decision: Some(decision),
        reason: reason.map(str::to_owned),
        path,
        rows: None,
        sample_titles: Vec::new(),
        task_fields: None,
        // Imported into the user's own Macro; they share it from there.
        shared: false,
        shared_reason: None,
        shareable: false,
        already_imported: None,
        dependency_of: Vec::new(),
        inline_on: Vec::new(),
    }
}

/// What an item becomes, and why it is skipped when it is.
fn plan_object(
    item: &Item,
    writer: &dyn DriveImportWriter,
) -> (ImportKind, DriveObject, Option<DriveLoss>) {
    let file = |file_type: Option<String>, export: Option<ExportFormat>| match file_type {
        Some(file_type) => (
            ImportKind::DriveFile,
            DriveObject::File {
                file_type,
                export,
                size: item.size,
            },
            None,
        ),
        None => (
            ImportKind::DriveFile,
            DriveObject::Skipped,
            Some(DriveLoss::UnsupportedFileType),
        ),
    };
    match item.kind {
        ItemKind::Folder => (ImportKind::DriveFolder, DriveObject::Folder, None),
        ItemKind::Document => (ImportKind::DriveDocument, DriveObject::Document, None),
        ItemKind::Spreadsheet => file(
            writer.file_type(
                &format!("{}.xlsx", item.name),
                ExportFormat::Xlsx.mime_type(),
            ),
            Some(ExportFormat::Xlsx),
        ),
        ItemKind::Presentation => file(
            writer.file_type(
                &format!("{}.pptx", item.name),
                ExportFormat::Pptx.mime_type(),
            ),
            Some(ExportFormat::Pptx),
        ),
        ItemKind::Shortcut => (
            ImportKind::DriveFile,
            DriveObject::Skipped,
            Some(DriveLoss::Shortcut),
        ),
        ItemKind::OtherGoogle => (
            ImportKind::DriveFile,
            DriveObject::Skipped,
            Some(DriveLoss::UnsupportedGoogleType),
        ),
        ItemKind::File if item.size.is_some_and(|size| size > FILE_LIMIT) => (
            ImportKind::DriveFile,
            DriveObject::Skipped,
            Some(DriveLoss::TooLarge),
        ),
        ItemKind::File => file(writer.file_type(&item.name, &item.mime_type), None),
    }
}

/// Every planned row, parents first: a root folder for My Drive, then the
/// tree breadth first as the reader listed it.
pub(in crate::domain::service) fn rows(
    inventory: &Inventory,
    writer: &dyn DriveImportWriter,
) -> Result<Vec<PlanRow>> {
    let root = inventory.root.to_string();
    let mut paths: HashMap<&str, Vec<String>> = HashMap::from([(root.as_str(), Vec::new())]);
    let mut planned: HashSet<&str> = HashSet::from([root.as_str()]);
    let mut warnings = inventory.warnings.clone();
    warnings.push(NOT_IMPORTED.to_owned());
    let mut rows = vec![PlanRow {
        kind: ImportKind::DriveFolder,
        foreign_id: root.clone(),
        parent_foreign_id: None,
        metadata: serde_json::to_value(DriveMeta {
            warnings,
            title: ROOT_TITLE.to_owned(),
            url: Some("https://drive.google.com/drive/my-drive".to_owned()),
            plan: plan_item(NotionDecision::Copy, None, Vec::new()),
            object: DriveObject::Folder,
            created: None,
            modified: None,
            losses: Vec::new(),
            summary: Some(PlanSummary {
                outside_my_drive: u32::try_from(inventory.outside_my_drive).unwrap_or(u32::MAX),
            }),
        })?,
    }];
    for item in &inventory.items {
        let parent = item
            .parent
            .as_ref()
            .map_or(root.as_str(), |parent| parent.as_str());
        // The reader lists parents first; an item whose folder was not
        // planned has nowhere to go and is left out.
        if !planned.contains(parent) {
            continue;
        }
        let path = paths.get(parent).cloned().unwrap_or_default();
        let (kind, object, loss) = plan_object(item, writer);
        if kind == ImportKind::DriveFolder {
            let mut inner = path.clone();
            inner.push(title(&item.name));
            paths.insert(item.id.as_str(), inner);
            planned.insert(item.id.as_str());
        }
        let plan = match loss {
            None => plan_item(NotionDecision::Copy, None, path),
            Some(loss) => plan_item(NotionDecision::Skip, Some(skip_reason(loss)), path),
        };
        rows.push(PlanRow {
            kind,
            foreign_id: item.id.to_string(),
            parent_foreign_id: Some(parent.to_owned()),
            metadata: serde_json::to_value(DriveMeta {
                warnings: Vec::new(),
                title: title(&item.name),
                url: Some(item_url(item)),
                plan,
                object,
                created: date(item.created.as_deref()),
                modified: date(item.modified.as_deref()),
                losses: loss.into_iter().collect(),
                summary: None,
            })?,
        });
    }
    Ok(rows)
}

fn skip_reason(loss: DriveLoss) -> &'static str {
    match loss {
        DriveLoss::TooLarge => "Larger than the 50 MB import limit.",
        DriveLoss::UnsupportedFileType => "Macro cannot store this file type.",
        DriveLoss::UnsupportedGoogleType => "This Google file type has nothing to import.",
        DriveLoss::Shortcut => "A shortcut; what it points to is imported where it lives.",
    }
}

/// Markdown without the images Drive's export embeds as `data:` URIs, which
/// would make each document as large as its pictures.
pub(in crate::domain::service) fn without_embedded_images(markdown: &str) -> String {
    let mut kept = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        // Reference definitions: `[image1]: <data:image/png;base64,...>`.
        if trimmed.starts_with('[')
            && let Some((_, target)) = trimmed.split_once("]:")
            && target
                .trim_start()
                .trim_start_matches('<')
                .starts_with("data:")
        {
            continue;
        }
        kept.push(strip_inline_data_images(line));
    }
    let mut out = kept.join("\n");
    if markdown.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Drop `![alt](data:...)` and the reference uses `![][image1]` of images
/// whose data was dropped.
fn strip_inline_data_images(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("![") {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(close) = after.find(']') else {
            out.push_str(after);
            return out;
        };
        let tail = &after[close + 1..];
        if let Some(target) = tail.strip_prefix('(')
            && target.trim_start().starts_with("data:")
            && let Some(end) = target.find(')')
        {
            rest = &target[end + 1..];
            continue;
        }
        if let Some(reference) = tail.strip_prefix('[')
            && let Some(end) = reference.find(']')
            && reference[..end].starts_with("image")
        {
            rest = &reference[end + 1..];
            continue;
        }
        out.push_str(&after[..close + 1]);
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// The review card's Drive section, from the current plan's rows.
pub(in crate::domain::service) fn report<'a>(
    rows: impl IntoIterator<Item = &'a ImportEntity>,
) -> Option<DriveReport> {
    let mut report = DriveReport {
        file_limit: FILE_LIMIT,
        ..DriveReport::default()
    };
    let mut losses: HashMap<DriveLoss, u32> = HashMap::new();
    let mut any = false;
    for row in rows {
        let Ok(meta) = serde_json::from_value::<DriveMeta>(row.metadata.clone()) else {
            continue;
        };
        any = true;
        if let Some(summary) = &meta.summary {
            report.outside_my_drive = summary.outside_my_drive;
        }
        for loss in &meta.losses {
            *losses.entry(*loss).or_default() += 1;
        }
        if row.status == ImportStatus::Discarded {
            continue;
        }
        match &meta.object {
            DriveObject::Folder => report.folders += 1,
            DriveObject::Document => report.documents += 1,
            DriveObject::File { size, .. } => {
                report.files += 1;
                report.bytes = report.bytes.saturating_add(size.unwrap_or(0));
            }
            DriveObject::Skipped => {}
        }
        if meta.plan.already_imported.is_some() {
            report.already_imported += 1;
        }
    }
    report.losses = DriveLoss::iter()
        .filter_map(|loss| {
            Some(DriveLossCount {
                loss,
                count: *losses.get(&loss)?,
            })
        })
        .collect();
    any.then_some(report)
}
