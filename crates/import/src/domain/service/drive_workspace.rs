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
use model_file_type::FileType;
use serde::{Deserialize, Serialize};
use strum::IntoEnumIterator;
use tracing::Instrument;
use unicode_segmentation::UnicodeSegmentation as _;
use uuid::Uuid;

use super::ImportServiceImpl;
use super::workspace::run::JobControl;
use crate::domain::models::{
    DriveLoss, DriveLossCount, DriveReport, ImportEntity, ImportKind, ImportSource, ImportStatus,
    NotionDecision, NotionPlanItem, ScanCounts, WrittenKind, WrittenObject,
};
use crate::domain::ports::{
    CanonicalImportRepo, DriveImportWriter, DriveTarget, EntityCreator, ImportError, ImportRepo,
    ImportVisibility, NotionPlanRepo, NotionRunRepo, PlanRow, PrivateFilingRefused, Result,
    SlackWorkspaceSource, SourceDates, WorkspaceWriter, WrittenObjects,
};

#[cfg(test)]
mod test;

/// The largest file an import downloads. Bigger files are a typed loss:
/// Pipedream's proxy answers within 30 seconds, and a download is held in
/// memory while it is stored.
pub(in crate::domain::service) const FILE_LIMIT: u64 = 50 * 1024 * 1024;
/// Google exports a Doc, Sheet or Slides deck only up to 10 MB; a longer
/// export is refused as too large.
pub(in crate::domain::service) const EXPORT_LIMIT: u64 = 10 * 1024 * 1024;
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

/// Facts about the whole inventory, kept on the plan's root row (the My
/// Drive it read) whatever that row's state, so the current review always
/// has them however many rows are finished.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::domain::service) struct PlanSummary {
    /// Items the account sees outside My Drive.
    pub outside_my_drive: u32,
    /// Items of this inventory already in Macro from an earlier import.
    #[serde(default)]
    pub already_imported: u32,
    /// When the plan was made: of several Drives' roots, the latest plan's
    /// is the current one, whatever else changed their rows since.
    #[serde(default)]
    pub planned_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// A Drive ledger row's metadata. `title`, `url`, `plan` and `warnings` are
/// the shared report's fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::domain::service) struct DriveMeta {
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
        self.check_rolled_out(user).await?;
        let drive = self.drive.as_ref().ok_or(NOT_AVAILABLE)?;
        if !drive.reader.connected(user).await? {
            return Err(DriveError::NotConnected.into());
        }
        Ok(())
    }

    #[tracing::instrument(name = "import.drive.plan", skip_all, fields(items, rows), err)]
    pub(super) async fn plan_drive(
        &self,
        user: &MacroUserIdStr<'static>,
        control: &JobControl,
    ) -> Result<()> {
        self.check_rolled_out(user).await?;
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
        // Items of this Drive still in Macro: staging checked each earlier
        // copy and renewed the deleted ones, so what stays imported is live.
        let listed: HashSet<&str> = found.items.iter().map(|item| item.id.as_str()).collect();
        let already = self
            .repo
            .list(user, Some(self.workspace_source), None)
            .await?
            .iter()
            .filter(|row| {
                row.user_id == user.as_ref()
                    && row.status == ImportStatus::Imported
                    && listed.contains(row.foreign_id.as_str())
            })
            .count();
        let summary = PlanSummary {
            outside_my_drive: u32::try_from(found.outside_my_drive).unwrap_or(u32::MAX),
            already_imported: u32::try_from(already).unwrap_or(u32::MAX),
            planned_at: Some(chrono::Utc::now()),
        };
        self.repo
            .set_inventory_summary(
                user,
                self.workspace_source,
                found.root.as_str(),
                serde_json::to_value(&summary)?,
            )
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
        self.check_rolled_out(user).await?;
        let drive = self.drive.clone().ok_or(NOT_AVAILABLE)?;
        let rows = self
            .repo
            .list(user, Some(self.workspace_source), None)
            .await?;
        let by_id: HashMap<Uuid, &ImportEntity> = rows
            .iter()
            .filter(|row| row.user_id == user.as_ref())
            .map(|row| (row.id, row))
            .collect();
        let todo: Vec<&ImportEntity> = by_id
            .values()
            .copied()
            .filter(|row| row.review_id == Some(review) && row.status == ImportStatus::Importing)
            .collect();
        // A resumed write whose approved rows were never claimed (its
        // process died between admitting the write and claiming them) has
        // nothing to do; it must not read as a finished import.
        if todo.is_empty() && by_id.values().any(|row| unclaimed_copy(row, review)) {
            return Err(ImportError::WriteNeverStarted);
        }
        let todo = parent_first(todo, &by_id);
        let ids: Vec<Uuid> = todo.iter().map(|row| row.id).collect();
        let mut state = WriteState {
            by_id,
            // Folders already in Macro, by ledger row; each write adds its own.
            folders: rows
                .iter()
                .filter(|row| {
                    row.user_id == user.as_ref()
                        && row.kind == ImportKind::DriveFolder
                        && row.status == ImportStatus::Imported
                })
                .filter_map(|row| Some((row.id, row.entity_id.as_deref()?.parse().ok()?)))
                .collect(),
            // Folders a stopped write already made, read once for the whole write.
            earlier: self
                .repo
                .written(user, &ids)
                .await?
                .into_iter()
                .filter(|object| object.kind == WrittenKind::Folder && object.object.is_empty())
                .map(|object| (object.import_id, object.macro_id))
                .collect(),
            failed: HashSet::new(),
            twins: HashMap::new(),
        };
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
                    let result = self.write_filed(user, row, &mut state, &drive).await;
                    match result {
                        Ok(Some(id)) => {
                            written += 1;
                            phase_written += 1;
                            if row.kind == ImportKind::DriveFolder {
                                state.folders.insert(row.id, id);
                            }
                        }
                        Ok(None) => {}
                        // Cut short by shutdown: the row stays importing for
                        // the process that adopts the run.
                        Err(_) if control.handed_over() => return Ok(phase_failed),
                        Err(error) => {
                            phase_failed += 1;
                            state.failed.insert(row.id);
                            let reason = write_failure(&error, row);
                            if connection_lost(&error) {
                                // Nothing more can be read: the run fails so
                                // the card asks to reconnect (a connection that
                                // disappeared reads as a lost grant mid-write);
                                // what is written stays, and the next approval
                                // resumes. A row that cannot be marked keeps
                                // that reason for the run.
                                if let Err(marking) =
                                    self.repo.mark_import_failed(user, row.id, reason).await
                                {
                                    tracing::warn!(error = %marking, "a Drive row could not be marked failed");
                                }
                                return Err(DriveError::AccessLost.into());
                            }
                            if !matches!(error, ImportError::Drive(_) | ImportError::NotReady(_)) {
                                // Macro's own failure; Drive's are typed and textless.
                                tracing::warn!(error = %error, "a Drive item could not be written");
                            }
                            self.repo.mark_import_failed(user, row.id, reason).await?;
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

    /// Write `row` where it is filed. A Doc or file an earlier attempt
    /// finished is settled before anything else. When the guard refuses the
    /// filing (its folder was shared after the check), the folder is
    /// replaced by a new private twin and the item written there once more.
    async fn write_filed(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        state: &mut WriteState<'_>,
        drive: &super::DriveImport,
    ) -> Result<Option<Uuid>> {
        let unfinished = if matches!(row.kind, ImportKind::DriveDocument | ImportKind::DriveFile) {
            match earlier_target(user, row, drive).await? {
                Earlier::Done => {
                    let id = document_id(row.id);
                    let marked = self.settle(user, row, id).await?;
                    return Ok(marked.map(|_| id));
                }
                Earlier::Unfinished => true,
                Earlier::Free => false,
            }
        } else {
            false
        };
        let folder = match self.destination(user, row, state, drive).await? {
            Destination::Folder(folder) => folder,
            Destination::Deferred => return Err(ImportError::NotReady(PARENT_FAILED)),
        };
        match self
            .write_drive_item(user, row, folder, unfinished, &mut state.earlier, drive)
            .await
        {
            Err(error) if refused(&error) => {
                let Some(parent) = row.parent_id.and_then(|id| state.by_id.get(&id).copied())
                else {
                    return Err(error);
                };
                let folder = self.private_twin(user, parent, true, state, drive).await?;
                self.write_drive_item(
                    user,
                    row,
                    Some(folder),
                    unfinished,
                    &mut state.earlier,
                    drive,
                )
                .await
            }
            written => written,
        }
    }

    /// Clear what an earlier attempt left unfinished under `row`'s id, now
    /// that its replacement content is in hand. `Some` when the row is
    /// settled instead: the copy turned out to be done meanwhile.
    async fn clear_unfinished(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        drive: &super::DriveImport,
    ) -> Result<Option<Option<Uuid>>> {
        let id = document_id(row.id);
        match drive.writer.clear_unfinished(user, id).await? {
            DriveTarget::Free => Ok(None),
            DriveTarget::Complete => {
                let marked = self.settle(user, row, id).await?;
                Ok(Some(marked.map(|_| id)))
            }
            DriveTarget::Trashed => Err(ImportError::NotReady(IN_TRASH)),
            DriveTarget::Stored | DriveTarget::Unfinished => {
                Err(ImportError::NotReady(STORED_CHANGED))
            }
        }
    }

    /// Record, before creating it, the document `row` writes. The marker
    /// keeps the row (and so its id, and the document id derived from it)
    /// through the next plan, so an item whose copy was made but whose row
    /// could not be marked imported is settled later, never copied twice.
    async fn record_intent(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
    ) -> Result<()> {
        self.repo
            .record_written(
                user,
                &[WrittenObject::own(
                    row.id,
                    WrittenKind::Document,
                    document_id(row.id),
                )],
            )
            .await?;
        Ok(())
    }

    /// Where `row` is filed. Its folder when that folder is in Macro, kept
    /// owner-only; at the top when the owner left the folder out (or it is
    /// the import's root); deferred when its folder failed in this write.
    async fn destination(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        state: &mut WriteState<'_>,
        drive: &super::DriveImport,
    ) -> Result<Destination> {
        let Some(parent) = row.parent_id.and_then(|id| state.by_id.get(&id).copied()) else {
            return Ok(Destination::Folder(None));
        };
        if state.failed.contains(&parent.id) {
            return Ok(Destination::Deferred);
        }
        match state.folders.get(&parent.id).copied() {
            Some(folder) => {
                let folder = self.owner_only(user, parent, folder, state, drive).await?;
                Ok(Destination::Folder(Some(folder)))
            }
            // Written parents come first, so an importing one was cut short.
            None if parent.status == ImportStatus::Importing => Ok(Destination::Deferred),
            None => Ok(Destination::Folder(None)),
        }
    }

    /// `folder` (Drive folder row `row`'s Macro folder) when no one but the
    /// owner can reach it, else its private twin: a personal folder of the
    /// same name, kept on the row as the latest `private_twin:<generation>`
    /// marker and reused while it is live and private, so an import never
    /// adds to a folder the owner shared. One twin per folder per write.
    async fn owner_only(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        folder: Uuid,
        state: &mut WriteState<'_>,
        drive: &super::DriveImport,
    ) -> Result<Uuid> {
        if let Some(twin) = state.twins.get(&row.id) {
            return Ok(*twin);
        }
        if !drive.writer.folder_is_shared(user, folder).await? {
            return Ok(folder);
        }
        self.private_twin(user, row, false, state, drive).await
    }

    /// Folder row `row`'s private twin: the latest recorded one while it is
    /// live and reaches no one else (unless `replace`, after the guard
    /// refused filing in it), else a new generation.
    async fn private_twin(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        replace: bool,
        state: &mut WriteState<'_>,
        drive: &super::DriveImport,
    ) -> Result<Uuid> {
        let latest = self
            .repo
            .written(user, &[row.id])
            .await?
            .into_iter()
            .filter(|object| object.kind == WrittenKind::Folder)
            .filter_map(|object| Some((twin_generation(&object.object)?, object.macro_id)))
            .max_by_key(|(generation, _)| *generation);
        if !replace
            && let Some((_, twin)) = latest
            && drive.writer.folder_exists(user, twin).await?
            && !drive.writer.folder_is_shared(user, twin).await?
        {
            state.twins.insert(row.id, twin);
            return Ok(twin);
        }
        let generation = latest.map_or(0, |(generation, _)| generation + 1);
        let parent = match Box::pin(self.destination(user, row, state, drive)).await? {
            Destination::Folder(parent) => parent,
            Destination::Deferred => None,
        };
        let meta: DriveMeta = serde_json::from_value(row.metadata.clone())?;
        let twin = drive
            .writer
            .create_folder(user, &meta.title, parent, ImportVisibility::Personal)
            .await?;
        self.repo
            .record_written(
                user,
                &[WrittenObject {
                    import_id: row.id,
                    kind: WrittenKind::Folder,
                    object: twin_key(generation),
                    macro_id: twin,
                }],
            )
            .await?;
        state.twins.insert(row.id, twin);
        Ok(twin)
    }

    /// Write one item and mark its row imported. `None` when its row left
    /// importing meanwhile, so nothing is filed under it.
    async fn write_drive_item(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        folder: Option<Uuid>,
        unfinished: bool,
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
                    .export(user, &file, ExportFormat::Markdown, EXPORT_LIMIT)
                    .await?;
                let exported = String::from_utf8(exported)
                    .map_err(|_| DriveError::Decode("a Doc's markdown export is not UTF-8"))?;
                let markdown = without_embedded_images(&exported);
                if unfinished && let Some(settled) = self.clear_unfinished(user, row, drive).await?
                {
                    return Ok(settled);
                }
                self.record_intent(user, row).await?;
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
                    Some(format) => {
                        drive
                            .reader
                            .export(user, &file, *format, EXPORT_LIMIT)
                            .await?
                    }
                    None => drive.reader.download(user, &file, FILE_LIMIT).await?,
                };
                if unfinished && let Some(settled) = self.clear_unfinished(user, row, drive).await?
                {
                    return Ok(settled);
                }
                self.record_intent(user, row).await?;
                drive
                    .writer
                    .create_file(
                        user,
                        document_id(row.id),
                        &meta.title,
                        *file_type,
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
        let marked = self.settle(user, row, id).await?;
        Ok(marked.map(|_| id))
    }

    /// Mark `row` imported as `id`, whose copy is in Macro. A failure here is
    /// [`ImportError::CopyNotRecorded`], never a failed save: the copy stays
    /// and the next run settles it.
    async fn settle(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        id: Uuid,
    ) -> Result<Option<()>> {
        self.repo
            .mark_imported(user, row.id, &id.to_string(), entity_type(row.kind), None)
            .await
            .map(|marked| marked.map(|_| ()))
            .map_err(|error| {
                tracing::warn!(error = %error, "a Drive copy could not be recorded");
                ImportError::CopyNotRecorded
            })
    }
}

/// What a write knows about the user's Drive ledger.
struct WriteState<'a> {
    /// Every row of the user's Drive ledger, by id.
    by_id: HashMap<Uuid, &'a ImportEntity>,
    /// Macro folders of folder rows, imported before or in this write.
    folders: HashMap<Uuid, Uuid>,
    /// Folders a stopped write made before its row was marked.
    earlier: HashMap<Uuid, Uuid>,
    /// Rows that failed in this write.
    failed: HashSet<Uuid>,
    /// Private twins resolved in this write, by folder row.
    twins: HashMap<Uuid, Uuid>,
}

/// Where a row is filed.
enum Destination {
    /// In this Macro folder, or at the top.
    Folder(Option<Uuid>),
    /// Not now: its folder failed in this write.
    Deferred,
}

/// The reason a row waits for its folder.
const PARENT_FAILED: &str = "Its folder could not be imported; plan again to retry it.";
/// The written-object key of a folder row's private twin of `generation`.
fn twin_key(generation: u32) -> String {
    format!("private_twin:{generation}")
}

/// The generation a written-object key names, when it is a private twin's.
fn twin_generation(key: &str) -> Option<u32> {
    key.strip_prefix("private_twin:")?.parse().ok()
}

/// Whether `row` is one of `review`'s items to copy that its write never
/// claimed: still staged, neither importing, imported nor left out.
fn unclaimed_copy(row: &ImportEntity, review: Uuid) -> bool {
    row.review_id == Some(review)
        && row.status == ImportStatus::Staged
        && serde_json::from_value::<DriveMeta>(row.metadata.clone())
            .is_ok_and(|meta| meta.plan.decision == Some(NotionDecision::Copy))
}

/// `rows` with every folder after its ancestors among them, then the rest;
/// ties keep ledger order. Built from parent links, never from row order.
fn parent_first<'a>(
    mut rows: Vec<&'a ImportEntity>,
    by_id: &HashMap<Uuid, &'a ImportEntity>,
) -> Vec<&'a ImportEntity> {
    let depth = |row: &ImportEntity| {
        let mut depth = 0usize;
        let mut current = row.parent_id;
        while let Some(parent) = current.and_then(|id| by_id.get(&id)) {
            depth += 1;
            // A malformed cycle stops here instead of looping.
            if depth > by_id.len() {
                break;
            }
            current = parent.parent_id;
        }
        depth
    };
    rows.sort_by_cached_key(|row| (depth(row), row.created_at, row.id));
    rows
}

/// Whether the user's Google Drive connection stopped working for every
/// read, not just this item's.
fn connection_lost(error: &ImportError) -> bool {
    matches!(
        error,
        ImportError::Drive(
            DriveError::NotConnected | DriveError::AccessLost | DriveError::MissingScope
        )
    )
}

/// Whether the guard refused filing because the destination is shared.
fn refused(error: &ImportError) -> bool {
    matches!(error, ImportError::Other(error) if error.downcast_ref::<PrivateFilingRefused>().is_some())
}

/// What an earlier attempt left for a Doc or file row, after anything
/// stored was finished in place.
enum Earlier {
    /// The copy is done: settle the row without reading Drive.
    Done,
    /// Something unfinished is there with no stored content: read Drive,
    /// then clear it and create the copy.
    Unfinished,
    /// Nothing is there.
    Free,
}

/// What an earlier attempt left under the row's id. A copy whose content
/// was stored but never marked ready is finished in place, never removed.
async fn earlier_target(
    user: &MacroUserIdStr<'static>,
    row: &ImportEntity,
    drive: &super::DriveImport,
) -> Result<Earlier> {
    let id = document_id(row.id);
    match drive.writer.prepare_target(user, id).await? {
        DriveTarget::Complete => Ok(Earlier::Done),
        DriveTarget::Stored => {
            if drive.writer.finish_stored(user, id).await? {
                Ok(Earlier::Done)
            } else {
                Err(ImportError::NotReady(STORED_CHANGED))
            }
        }
        DriveTarget::Unfinished => Ok(Earlier::Unfinished),
        DriveTarget::Free => Ok(Earlier::Free),
        DriveTarget::Trashed => Err(ImportError::NotReady(IN_TRASH)),
    }
}

/// The reason a row whose copy was made could not be marked imported.
pub(super) const COPY_NOT_RECORDED: &str = "Its copy is in Macro, but Macro could not record it yet; the next run settles it without copying it again.";
/// The reason a row waits on a copy in the user's trash.
const IN_TRASH: &str =
    "Its earlier copy is in your trash; restore it, or empty the trash and plan again.";
/// The reason a row waits on a stored copy that changed while it was finished.
const STORED_CHANGED: &str =
    "Its earlier copy changed while Macro was finishing it; plan again to retry it.";

/// What a failed row shows: Macro's own words for each kind of failure,
/// never Drive's text or a file's name.
fn write_failure(error: &ImportError, row: &ImportEntity) -> &'static str {
    let ImportError::Drive(error) = error else {
        return match error {
            ImportError::NotReady(reason) => reason,
            ImportError::NotRolledOut(_) => {
                "The Google Drive import is not turned on for this account."
            }
            ImportError::CopyNotRecorded => COPY_NOT_RECORDED,
            _ => "Macro could not save this item; plan again to retry it.",
        };
    };
    let export = serde_json::from_value::<DriveMeta>(row.metadata.clone())
        .ok()
        .and_then(|meta| match meta.object {
            DriveObject::Document => Some(ExportFormat::Markdown),
            DriveObject::File { export, .. } => export,
            DriveObject::Folder | DriveObject::Skipped => None,
        });
    match error {
        DriveError::ExportTooLarge => match export {
            Some(ExportFormat::Markdown) | None => {
                "Google Drive would not export this Doc because it is too large."
            }
            Some(ExportFormat::Xlsx) => {
                "Google Drive would not export this Sheet because it is too large."
            }
            Some(ExportFormat::Pptx) => {
                "Google Drive would not export this Slides deck because it is too large."
            }
        },
        DriveError::TooLarge { .. } => "Larger than the 50 MB import limit.",
        DriveError::SizeUnknown => "Google Drive does not say how large this file is.",
        DriveError::Restricted => "Its owner does not allow downloading it.",
        DriveError::Trashed => "It was moved to the trash in Google Drive.",
        DriveError::AccessDenied => "Google Drive no longer lets you read it.",
        DriveError::NotFound => "It is no longer in Google Drive.",
        DriveError::NotConnected => "Google Drive is not connected; reconnect it and plan again.",
        DriveError::AccessLost => {
            "The Google Drive connection stopped working; reconnect it and plan again."
        }
        DriveError::ProjectQuota => {
            "Macro's daily Google Drive quota is used up; try again tomorrow."
        }
        DriveError::InvalidValue { .. } | DriveError::ListingIncomplete => {
            "Google Drive could not list this item; plan again."
        }
        DriveError::MissingScope => {
            "The Google Drive connection may not read files; reconnect it and plan again."
        }
        DriveError::RateLimited => {
            "Google Drive's quota for your account ran out; try again later."
        }
        DriveError::Unavailable | DriveError::Transport(_) => {
            "Google Drive could not be reached; try again later."
        }
        DriveError::Upstream { .. } | DriveError::Decode(_) => {
            "Google Drive could not give this item; plan again to retry it."
        }
    }
}

/// `value` as a Macro name: trimmed, cut to `limit` graphemes (what the
/// destination takes), never empty. Returns Drive's name too when it had to
/// be cut.
fn title(value: &str, limit: usize) -> (String, Option<String>) {
    let value = value.trim();
    if value.is_empty() {
        return ("Untitled".to_owned(), None);
    }
    let cut: String = value.graphemes(true).take(limit).collect();
    let source = (cut.len() < value.len()).then(|| value.to_owned());
    (cut, source)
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
    let skipped = |kind, loss| (kind, DriveObject::Skipped, Some(loss));
    let file = |file_type: Option<FileType>, export: Option<ExportFormat>| match file_type {
        Some(file_type) => (
            ImportKind::DriveFile,
            DriveObject::File {
                file_type,
                export,
                // A Sheet's or deck's listed size is not its export's.
                size: if export.is_some() { None } else { item.size },
            },
            None,
        ),
        None => skipped(ImportKind::DriveFile, DriveLoss::UnsupportedFileType),
    };
    let restricted = !item.can_download;
    match item.kind {
        ItemKind::Folder => (ImportKind::DriveFolder, DriveObject::Folder, None),
        ItemKind::Document if restricted => {
            skipped(ImportKind::DriveDocument, DriveLoss::Restricted)
        }
        ItemKind::Document => (ImportKind::DriveDocument, DriveObject::Document, None),
        ItemKind::Spreadsheet | ItemKind::Presentation | ItemKind::File if restricted => {
            skipped(ImportKind::DriveFile, DriveLoss::Restricted)
        }
        ItemKind::Spreadsheet => file(
            writer.file_type(&format!("{}.xlsx", item.name)),
            Some(ExportFormat::Xlsx),
        ),
        ItemKind::Presentation => file(
            writer.file_type(&format!("{}.pptx", item.name)),
            Some(ExportFormat::Pptx),
        ),
        ItemKind::Shortcut => skipped(ImportKind::DriveFile, DriveLoss::Shortcut),
        ItemKind::OtherGoogle => skipped(ImportKind::DriveFile, DriveLoss::UnsupportedGoogleType),
        ItemKind::File => match item.size {
            None => skipped(ImportKind::DriveFile, DriveLoss::UnknownSize),
            Some(size) if size > FILE_LIMIT => skipped(ImportKind::DriveFile, DriveLoss::TooLarge),
            Some(_) => file(writer.file_type(&item.name), None),
        },
    }
}

/// What the whole inventory says, once per plan: what a Drive import never
/// brings over, and items Drive described too incompletely to plan.
fn inventory_notices(inventory: &Inventory) -> Vec<String> {
    let mut notices = vec![NOT_IMPORTED.to_owned()];
    match inventory.warnings.len() {
        0 => {}
        1 => notices.push("An item Drive described incompletely was skipped.".to_owned()),
        skipped => notices.push(format!(
            "{skipped} items Drive described incompletely were skipped."
        )),
    }
    notices
}

/// Every planned row, parents first: a root folder for My Drive, then the
/// tree breadth first as the reader listed it. Every row carries the
/// inventory's notices; its totals go on the root row once staged
/// ([`NotionRunRepo::set_inventory_summary`]).
pub(in crate::domain::service) fn rows(
    inventory: &Inventory,
    writer: &dyn DriveImportWriter,
) -> Result<Vec<PlanRow>> {
    let root = inventory.root.to_string();
    let mut paths: HashMap<&str, Vec<String>> = HashMap::from([(root.as_str(), Vec::new())]);
    let mut planned: HashSet<&str> = HashSet::from([root.as_str()]);
    let notices = inventory_notices(inventory);
    let mut rows = vec![PlanRow {
        kind: ImportKind::DriveFolder,
        foreign_id: root.clone(),
        parent_foreign_id: None,
        metadata: serde_json::to_value(DriveMeta {
            warnings: notices.clone(),
            title: ROOT_TITLE.to_owned(),
            source_title: None,
            url: Some("https://drive.google.com/drive/my-drive".to_owned()),
            plan: plan_item(NotionDecision::Copy, None, Vec::new()),
            object: DriveObject::Folder,
            created: None,
            modified: None,
            losses: Vec::new(),
            summary: None,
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
        let limit = writer.name_limit(kind == ImportKind::DriveFolder);
        let (name, source_title) = title(&item.name, limit);
        if kind == ImportKind::DriveFolder {
            let mut inner = path.clone();
            inner.push(name.clone());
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
                warnings: notices.clone(),
                title: name,
                source_title,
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
        DriveLoss::UnknownSize => "Google Drive does not say how large this file is.",
        DriveLoss::Restricted => "Its owner does not allow downloading it.",
        DriveLoss::UnsupportedFileType => "Macro cannot store this file type.",
        DriveLoss::UnsupportedGoogleType => "This Google file type has nothing to import.",
        DriveLoss::Shortcut => "A shortcut; what it points to is imported where it lives.",
    }
}

/// Markdown without the images Drive's export embeds as `data:` URIs, which
/// would make each document as large as its pictures: inline and reference
/// images whose destination is a `data:` URI, and the reference definitions
/// only those images use. Code, links (even to a `data:` definition) and
/// images hosted elsewhere stay exactly as written. The plan's notice says
/// Docs' images stay in Drive.
pub(in crate::domain::service) fn without_embedded_images(markdown: &str) -> String {
    use pulldown_cmark::{CowStr, Event, LinkType, Options, Parser, Tag};

    let embedded = |destination: &str| destination.trim_start().starts_with("data:");
    let parser = Parser::new_ext(markdown, Options::empty()).into_offset_iter();
    let definitions: Vec<(String, std::ops::Range<usize>, bool)> = parser
        .reference_definitions()
        .iter()
        .map(|(label, definition)| {
            (
                label.to_lowercase(),
                definition.span.clone(),
                embedded(&definition.dest),
            )
        })
        .collect();
    let reference = |link_type: LinkType, id: &CowStr<'_>| {
        matches!(
            link_type,
            LinkType::Reference | LinkType::Collapsed | LinkType::Shortcut
        )
        .then(|| id.to_lowercase())
    };
    let mut cut: Vec<std::ops::Range<usize>> = Vec::new();
    let mut by_images = HashSet::new();
    let mut by_links = HashSet::new();
    for (event, range) in parser {
        match event {
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                id,
                ..
            }) if embedded(&dest_url) => {
                by_images.extend(reference(link_type, &id));
                cut.push(range);
            }
            Event::Start(Tag::Link { link_type, id, .. }) => {
                by_links.extend(reference(link_type, &id));
            }
            _ => {}
        }
    }
    for (label, span, data) in definitions {
        if data && by_images.contains(&label) && !by_links.contains(&label) {
            // The definition's line goes with it.
            let end = if markdown[span.end..].starts_with('\n') {
                span.end + 1
            } else {
                span.end
            };
            cut.push(span.start..end);
        }
    }
    cut.sort_by_key(|range| range.start);
    let mut out = String::with_capacity(markdown.len());
    let mut at = 0;
    for range in cut {
        // An image inside a removed one is already gone.
        if range.start < at {
            continue;
        }
        out.push_str(&markdown[at..range.start]);
        at = range.end;
    }
    out.push_str(&markdown[at..]);
    out
}

/// The review card's Drive section, from the current plan's rows.
pub(in crate::domain::service) fn report<'a>(
    rows: impl IntoIterator<Item = &'a ImportEntity>,
    ledger: &[ImportEntity],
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
        for loss in &meta.losses {
            *losses.entry(*loss).or_default() += 1;
        }
        if row.status == ImportStatus::Discarded {
            continue;
        }
        match &meta.object {
            DriveObject::Folder => report.folders += 1,
            DriveObject::Document => report.documents += 1,
            DriveObject::File { size, export, .. } => {
                report.files += 1;
                match (export, size) {
                    (Some(_), _) => report.exports += 1,
                    (None, size) => report.bytes = report.bytes.saturating_add(size.unwrap_or(0)),
                }
            }
            DriveObject::Skipped => {}
        }
    }
    // The latest plan's totals, on its root row whatever that row's state:
    // by when each root was planned, not when its row last changed, so a
    // replan of an older Drive reports that Drive.
    let summary = ledger
        .iter()
        .filter(|row| {
            row.source == ImportSource::GoogleDrive
                && row.kind == ImportKind::DriveFolder
                && row.parent_id.is_none()
        })
        .filter_map(|row| {
            serde_json::from_value::<DriveMeta>(row.metadata.clone())
                .ok()?
                .summary
        })
        .max_by_key(|summary| summary.planned_at);
    if let Some(summary) = summary {
        any = true;
        report.outside_my_drive = summary.outside_my_drive;
        report.already_imported = summary.already_imported;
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
