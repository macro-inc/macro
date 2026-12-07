//! Writing an approved plan: folders parent-first, owner-only filing,
//! resumable Docs and files, and settlement.

use super::*;
use crate::ports::{
    CopyFingerprint, DriveCopy, DriveReservation, DriveRowFailure, RunAttempt, StaleCopyOutcome,
};
use documents_core::content::DocumentContentLocation;

/// Kinds in write order: folders before what is filed in them.
pub(super) const WRITE_ORDER: [ImportKind; 3] = [
    ImportKind::DriveFolder,
    ImportKind::DriveDocument,
    ImportKind::DriveFile,
];

impl<R, S, C, W, N> ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    S::Tools: crate::service::ImportMcpTools<ImportServiceImpl<R, S, C, W, N>>,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    #[tracing::instrument(name = "import.drive.write", skip_all, fields(%review, written, failed, stale), err)]
    pub(in crate::service) async fn write_drive(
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
        // The attempt that took or adopted the run for this write: every
        // copy it publishes or removes, and every row it marks failed, is
        // fenced on it, so a writer that lost the run changes nothing.
        let attempt = RunAttempt(control.attempt());
        // Stale copies an earlier write left (a writer that lost its run
        // and created its copy late) are resolved first.
        self.sweep_stale(user, attempt).await;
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
            attempt,
            control,
            reserved: HashSet::new(),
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
                            let reason = write_failure(&error, row);
                            let stop = stops_the_write(&error);
                            if stop.is_none()
                                && !matches!(
                                    error,
                                    ImportError::Drive(_) | ImportError::NotReady(_)
                                )
                            {
                                // Macro's own failure; Drive's are typed and textless.
                                tracing::warn!(error = %error, "a Drive item could not be written");
                            }
                            // Marked in one transaction with the attempt
                            // check: a row of a run another attempt holds is
                            // that attempt's, so this write stops and marks
                            // nothing.
                            let marked = self
                                .repo
                                .fail_drive_row(user, state.attempt, row.id, reason)
                                .await;
                            match (marked, stop) {
                                (Ok(DriveRowFailure::Superseded), _) => {
                                    control.superseded();
                                    return Ok(phase_failed);
                                }
                                // Nothing more can be read: the run fails
                                // with why (reconnect for a lost connection,
                                // which includes one that disappeared
                                // mid-write; try tomorrow for the daily
                                // quota); what is written stays, and the next
                                // approval resumes. A row that cannot be
                                // marked keeps that reason for the run.
                                (marked, Some(stop)) => {
                                    if let Err(marking) = marked {
                                        tracing::warn!(error = %marking, "a Drive row could not be marked failed");
                                    }
                                    return Err(stop.into());
                                }
                                (Ok(_), None) => {
                                    phase_failed += 1;
                                    state.failed.insert(row.id);
                                }
                                (Err(marking), None) => return Err(marking),
                            }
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
        if !control.handed_over() {
            self.sweep_stale(user, attempt).await;
        }
        let span = tracing::Span::current();
        span.record("written", written);
        span.record("failed", failed);
        Ok(failed)
    }

    /// Write `row` where it is filed. A Doc or file an earlier attempt
    /// finished is settled before anything else, and one it left unfinished
    /// is written again under a new id, never over the old one. When the
    /// guard refuses the filing (its folder was shared after the check), the
    /// folder is replaced by a new private twin and the item written there
    /// once more.
    async fn write_filed(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        state: &mut WriteState<'_>,
        drive: &super::super::DriveImport,
    ) -> Result<Option<Uuid>> {
        let copy = if matches!(row.kind, ImportKind::DriveDocument | ImportKind::DriveFile) {
            match self.copy_target(user, row, state, drive).await? {
                CopyTarget::Settled(id) => return Ok(Some(id)),
                CopyTarget::Write(copy) => Some(copy),
            }
        } else {
            None
        };
        let folder = match self.destination(user, row, state, drive).await? {
            Destination::Folder(folder) => folder,
            Destination::Deferred => return Err(ImportError::NotReady(PARENT_FAILED)),
        };
        match self
            .write_drive_item(user, row, folder, copy.as_ref(), state, drive)
            .await
        {
            Err(error) if refused(&error) => {
                let Some(parent) = row.parent_id.and_then(|id| state.by_id.get(&id).copied())
                else {
                    return Err(error);
                };
                let folder = self.private_twin(user, parent, true, state, drive).await?;
                self.write_drive_item(user, row, Some(folder), copy.as_ref(), state, drive)
                    .await
            }
            written => written,
        }
    }

    /// Where a Doc or file row's copy stands: the latest generation of its
    /// document (recorded as `WrittenKind::Document` markers) is settled when
    /// it is whole, published in place when its content is stored, and
    /// otherwise a new generation is written, keeping the old one until the
    /// row points at its replacement.
    async fn copy_target(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        state: &WriteState<'_>,
        drive: &super::super::DriveImport,
    ) -> Result<CopyTarget> {
        let mut generations: Vec<(u32, Uuid)> = self
            .repo
            .written(user, &[row.id])
            .await?
            .into_iter()
            .filter(|object| object.kind == WrittenKind::Document)
            .filter_map(|object| Some((copy_generation(&object.object)?, object.macro_id)))
            .collect();
        generations.sort_unstable();
        let (generation, id) = generations
            .last()
            .copied()
            .unwrap_or((0, document_id(row.id)));
        let older: Vec<Uuid> = generations
            .iter()
            .map(|(_, older)| *older)
            .filter(|older| *older != id)
            .collect();
        let mut target = drive.writer.prepare_target(user, id).await?;
        // A stored copy is published where it was filed only while that
        // folder still reaches no one but the owner: one shared since (the
        // write stopped, then the owner shared it) gets a new copy, filed
        // owner-only like any other, and the stored one is kept unpublished.
        if let DriveTarget::Stored {
            folder: Some(folder),
        } = target
            && drive.writer.folder_is_shared(user, folder).await?
        {
            target = DriveTarget::Unfinished;
        }
        if matches!(target, DriveTarget::Complete | DriveTarget::Stored { .. }) {
            let publish = matches!(target, DriveTarget::Stored { .. });
            if self
                .publish_copy(user, row, id, publish, &older, state)
                .await?
            {
                return Ok(CopyTarget::Settled(id));
            }
            // It changed meanwhile: look once more, never take it as done.
            target = match drive.writer.prepare_target(user, id).await? {
                DriveTarget::Complete | DriveTarget::Stored { .. } => DriveTarget::Unfinished,
                other => other,
            };
        }
        Ok(match target {
            DriveTarget::Trashed => return Err(ImportError::NotReady(IN_TRASH)),
            // Nothing at all is there: write it under this generation's id.
            DriveTarget::Free => CopyTarget::Write(Copy {
                id,
                generation,
                superseded: older,
            }),
            DriveTarget::Complete | DriveTarget::Stored { .. } | DriveTarget::Unfinished => {
                let next = generation + 1;
                CopyTarget::Write(Copy {
                    id: generation_id(row.id, next),
                    generation: next,
                    superseded: older.into_iter().chain([id]).collect(),
                })
            }
        })
    }

    /// Settle `row` on copy `id`, publishing it first when `publish` (it is
    /// Pending), in one transaction fenced on this write's attempt
    /// ([`NotionRunRepo::publish_drive_copy`]); then resolve the copies it
    /// replaced (`superseded`: trashed or kept), fenced the same way. `false` when the copy
    /// could not be settled as it stands. A superseded attempt stops the
    /// write and changes nothing.
    async fn publish_copy(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        id: Uuid,
        publish: bool,
        superseded: &[Uuid],
        state: &WriteState<'_>,
    ) -> Result<bool> {
        let copy = DriveCopy {
            row: row.id,
            document: id,
            entity_type: entity_type(row.kind),
            publish,
            location: match row.kind {
                ImportKind::DriveDocument => DocumentContentLocation::SyncService,
                _ => DocumentContentLocation::ObjectStorage,
            },
        };
        let settled = self
            .repo
            .publish_drive_copy(user, state.attempt, &copy)
            .await;
        let settled = match settled {
            Ok(settled) => settled,
            Err(error) => {
                tracing::warn!(error = %error, "a Drive copy could not be recorded");
                self.check_attempt(user, state).await?;
                return Err(ImportError::CopyNotRecorded);
            }
        };
        if !settled {
            self.check_attempt(user, state).await?;
            return Ok(false);
        }
        // Only now that the row points at this copy: what it replaced.
        for old in superseded {
            match self
                .repo
                .remove_superseded_drive_copy(user, state.attempt, row.id, *old)
                .await
            {
                Ok(outcome) => Self::after_stale(*old, outcome),
                Err(error) => {
                    tracing::warn!(error = %error, document_id = %old, "a superseded Drive copy was left in place");
                }
            }
        }
        Ok(true)
    }

    /// Right after creating copy `id`: when another attempt holds the run
    /// now, stop the write, resolving the copy as stale first. It goes only
    /// once the adopter has published a different copy for the row and the
    /// owner has not touched it; otherwise it stays (it may be the only
    /// durable copy) and the sweeps resolve it later.
    async fn check_created(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        id: Uuid,
        state: &WriteState<'_>,
    ) -> Result<()> {
        if self
            .repo
            .holds_attempt(user, self.workspace_source, state.attempt)
            .await?
        {
            return Ok(());
        }
        let outcome = self.repo.discard_stale_drive_copy(user, row.id, id).await?;
        Self::after_stale(id, outcome);
        state.control.superseded();
        Err(ImportError::NotReady(SUPERSEDED))
    }

    /// A stale copy is trashed, kept or left for later, never deleted, and
    /// nothing stored under its id is touched: the trash's expiry purges a
    /// trashed copy's content with it.
    fn after_stale(document: Uuid, outcome: StaleCopyOutcome) {
        tracing::debug!(document_id = %document, outcome = ?outcome, "stale Drive copy");
    }

    /// Resolve `user`'s stale Drive copies (earlier generations of rows
    /// settled on another copy, and copies a renewal carried over), fenced
    /// on this write's attempt. Run when a write starts and when it ends.
    /// Best effort.
    async fn sweep_stale(&self, user: &MacroUserIdStr<'static>, attempt: RunAttempt) {
        let stale = match self.repo.stale_drive_copies(Some(user), SWEEP_LIMIT).await {
            Ok(stale) => stale,
            Err(error) => {
                tracing::warn!(error = %error, "stale Drive copies could not be listed");
                return;
            }
        };
        for copy in stale {
            match self
                .repo
                .remove_superseded_drive_copy(user, attempt, copy.row, copy.document)
                .await
            {
                Ok(outcome) => Self::after_stale(copy.document, outcome),
                Err(error) => {
                    tracing::warn!(error = %error, document_id = %copy.document, "a stale Drive copy was left in place");
                }
            }
        }
        if let Err(error) = self.repo.finish_stale_sweep(user).await {
            tracing::warn!(error = %error, "the stale Drive copy sweep could not be marked done");
        }
    }

    test_visible! {
    /// The reaper's pass: resolve stale Drive copies of users with no Drive
    /// write running, so a late copy is resolved even when its owner never
    /// imports again. Best effort.
    #[tracing::instrument(name = "import.drive.sweep_stale", skip_all, fields(stale))]
    pub(in crate::service) async fn sweep_stale_drive_copies(&self) {
        if self.drive.is_none() {
            return;
        }
        let stale = match self.repo.stale_drive_copies(None, SWEEP_LIMIT).await {
            Ok(stale) => stale,
            Err(error) => {
                tracing::warn!(error = %error, "stale Drive copies could not be listed");
                return;
            }
        };
        tracing::Span::current().record("stale", stale.len());
        let mut owners: Vec<MacroUserIdStr<'static>> = Vec::new();
        for copy in stale {
            match self
                .repo
                .discard_stale_drive_copy(&copy.user, copy.row, copy.document)
                .await
            {
                Ok(outcome) => Self::after_stale(copy.document, outcome),
                Err(error) => {
                    tracing::warn!(error = %error, document_id = %copy.document, "a stale Drive copy was left in place");
                }
            }
            if !owners.contains(&copy.user) {
                owners.push(copy.user);
            }
        }
        for owner in owners {
            if let Err(error) = self.repo.finish_stale_sweep(&owner).await {
                tracing::warn!(error = %error, "the stale Drive copy sweep could not be marked done");
            }
        }
    }
    }

    /// Stop the write when another attempt holds its run now.
    async fn check_attempt(
        &self,
        user: &MacroUserIdStr<'static>,
        state: &WriteState<'_>,
    ) -> Result<()> {
        if !self
            .repo
            .holds_attempt(user, self.workspace_source, state.attempt)
            .await?
        {
            state.control.superseded();
            return Err(ImportError::NotReady(SUPERSEDED));
        }
        Ok(())
    }

    /// Reserve `copy`'s generation for this write before creating it
    /// ([`NotionRunRepo::reserve_drive_copy`], fenced on the attempt). A
    /// generation reserved before belongs to an earlier attempt, which may
    /// still create it, so this write takes the next one and resolves the
    /// earlier one once its own copy is published. A generation this write
    /// already reserved (a filing retried in a private twin) is kept, with
    /// the fingerprint of where it is filed now.
    async fn reserve_copy(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        copy: &Copy,
        fingerprint: &CopyFingerprint,
        state: &mut WriteState<'_>,
    ) -> Result<Copy> {
        let mut copy = copy.clone();
        for _ in 0..MAX_RESERVATIONS {
            match self
                .repo
                .reserve_drive_copy(
                    user,
                    state.attempt,
                    row.id,
                    &copy_key(copy.generation),
                    copy.id,
                    fingerprint,
                    state.reserved.contains(&copy.id),
                )
                .await?
            {
                DriveReservation::Reserved => {
                    state.reserved.insert(copy.id);
                    return Ok(copy);
                }
                DriveReservation::Taken => {
                    copy.superseded.push(copy.id);
                    copy.generation += 1;
                    copy.id = generation_id(row.id, copy.generation);
                }
                DriveReservation::NotImporting => {
                    return Err(ImportError::NotReady(COPY_CHANGED));
                }
                DriveReservation::Superseded => {
                    state.control.superseded();
                    return Err(ImportError::NotReady(SUPERSEDED));
                }
            }
        }
        Err(ImportError::NotReady(COPY_CHANGED))
    }

    /// Where `row` is filed. Its folder when that folder is in Macro, kept
    /// owner-only; at the top when the owner left the folder out (or it is
    /// the import's root); deferred when its folder failed in this write.
    async fn destination(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        state: &mut WriteState<'_>,
        drive: &super::super::DriveImport,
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
    /// adds to a folder the owner shared. One twin per folder per write,
    /// until the owner deletes or shares that twin: then it is replaced.
    async fn owner_only(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        folder: Uuid,
        state: &mut WriteState<'_>,
        drive: &super::super::DriveImport,
    ) -> Result<Uuid> {
        if let Some(twin) = state.twins.get(&row.id).copied() {
            if drive.writer.folder_exists(user, twin).await?
                && !drive.writer.folder_is_shared(user, twin).await?
            {
                return Ok(twin);
            }
            state.twins.remove(&row.id);
            return self.private_twin(user, row, true, state, drive).await;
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
        drive: &super::super::DriveImport,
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
        let twin = match drive
            .writer
            .create_folder(user, &meta.title, parent, ImportVisibility::Personal)
            .await
            .map_err(ImportError::from)
        {
            // The parent was shared after it was checked: the guard refused
            // the twin, so it goes in the parent's own new twin instead.
            Err(error) if refused(&error) => {
                let Some(parent_row) = row.parent_id.and_then(|id| state.by_id.get(&id).copied())
                else {
                    return Err(error);
                };
                state.twins.remove(&parent_row.id);
                let parent =
                    Box::pin(self.private_twin(user, parent_row, true, state, drive)).await?;
                drive
                    .writer
                    .create_folder(user, &meta.title, Some(parent), ImportVisibility::Personal)
                    .await?
            }
            created => created?,
        };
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
        copy: Option<&Copy>,
        state: &mut WriteState<'_>,
        drive: &super::super::DriveImport,
    ) -> Result<Option<Uuid>> {
        let meta: DriveMeta = serde_json::from_value(row.metadata.clone())?;
        let file = import_drive_core::FileId::try_from(row.foreign_id.clone())?;
        let dates = match (meta.created, meta.modified) {
            (Some(created), Some(modified)) => Some(SourceDates {
                created,
                last_edited: modified,
            }),
            _ => None,
        };
        let visibility = ImportVisibility::Personal;
        // The generation this write reserved and creates, for a Doc or file.
        let mut reserved: Option<Copy> = None;
        let id = match &meta.object {
            DriveObject::Folder => match state.earlier.get(&row.id).copied() {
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
                    state.earlier.insert(row.id, id);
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
                let fingerprint = CopyFingerprint {
                    name: drive.writer.copy_name(&meta.title, None),
                    folder,
                    content: None,
                };
                let copy = self
                    .reserve_copy(
                        user,
                        row,
                        copy.ok_or(ImportError::NotReady(NO_TARGET))?,
                        &fingerprint,
                        state,
                    )
                    .await?;
                let id = copy.id;
                reserved = Some(copy);
                drive
                    .writer
                    .create_markdown(user, id, &meta.title, &markdown, folder, dates, visibility)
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
                let fingerprint = CopyFingerprint {
                    name: drive.writer.copy_name(&meta.title, Some(*file_type)),
                    folder,
                    content: Some(documents_core::content::content_sha(&bytes)),
                };
                let copy = self
                    .reserve_copy(
                        user,
                        row,
                        copy.ok_or(ImportError::NotReady(NO_TARGET))?,
                        &fingerprint,
                        state,
                    )
                    .await?;
                let id = copy.id;
                reserved = Some(copy);
                drive
                    .writer
                    .create_file(
                        user,
                        id,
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
        if reserved.is_some() {
            self.check_created(user, row, id, state).await?;
        }
        match reserved {
            // A Doc or file is published and settled together, fenced.
            Some(copy) => {
                if self
                    .publish_copy(user, row, id, true, &copy.superseded, state)
                    .await?
                {
                    Ok(Some(id))
                } else {
                    Err(ImportError::NotReady(COPY_CHANGED))
                }
            }
            None => {
                let marked = self.settle(user, row, id).await?;
                Ok(marked.map(|_| id))
            }
        }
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
pub(super) struct WriteState<'a> {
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
    /// The attempt this write is, which fences what it publishes or removes.
    pub(super) attempt: RunAttempt,
    /// The write's job, stopped when the attempt turns out superseded.
    pub(super) control: &'a JobControl,
    /// Copies this write reserved (by document id).
    pub(super) reserved: HashSet<Uuid>,
}

/// Where a row is filed.
pub(super) enum Destination {
    /// In this Macro folder, or at the top.
    Folder(Option<Uuid>),
    /// Not now: its folder failed in this write.
    Deferred,
}

/// The reason a row waits for its folder.
pub(super) const PARENT_FAILED: &str = "Its folder could not be imported; plan again to retry it.";
/// The written-object key of a folder row's private twin of `generation`.
pub(super) fn twin_key(generation: u32) -> String {
    format!("private_twin:{generation}")
}

/// The generation a written-object key names, when it is a private twin's.
pub(super) fn twin_generation(key: &str) -> Option<u32> {
    key.strip_prefix("private_twin:")?.parse().ok()
}

/// `rows` with every folder after its ancestors among them, then the rest;
/// ties keep ledger order. Built from parent links, never from row order.
pub(super) fn parent_first<'a>(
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

/// Why every further read would fail, when `error` says so: the user's
/// Google Drive connection stopped working (it is gone, needs
/// reauthorization, or lost its grant or scope), or Macro's daily project
/// quota ran out.
pub(super) fn stops_the_write(error: &ImportError) -> Option<DriveError> {
    match error {
        ImportError::Drive(
            DriveError::NotConnected | DriveError::AccessLost | DriveError::MissingScope,
        ) => Some(DriveError::AccessLost),
        ImportError::Drive(DriveError::ProjectQuota) => Some(DriveError::ProjectQuota),
        _ => None,
    }
}

/// Whether the guard refused filing because the destination is shared.
pub(super) fn refused(error: &ImportError) -> bool {
    matches!(error, ImportError::Other(error) if error.downcast_ref::<PrivateFilingRefused>().is_some())
}

/// What a Doc or file row writes: the document id of its generation and
/// the earlier generations' ids to remove once the row points at it.
#[derive(Clone)]
pub(super) struct Copy {
    id: Uuid,
    generation: u32,
    superseded: Vec<Uuid>,
}

/// Where a Doc or file row's copy stands.
pub(super) enum CopyTarget {
    /// The row is settled on copy `id`, without reading Drive.
    Settled(Uuid),
    /// Read Drive and write this copy.
    Write(Copy),
}

/// The document id of `row`'s copy of `generation`: the first keeps the
/// original ledger-derived id.
pub(super) fn generation_id(row: Uuid, generation: u32) -> Uuid {
    if generation == 0 {
        document_id(row)
    } else {
        Uuid::new_v5(&row, format!("drive-document:{generation}").as_bytes())
    }
}

/// The written-object key of a copy of `generation`.
pub(super) fn copy_key(generation: u32) -> String {
    if generation == 0 {
        String::new()
    } else {
        format!("generation:{generation}")
    }
}

/// The generation a copy's written-object key names.
pub(super) fn copy_generation(key: &str) -> Option<u32> {
    if key.is_empty() {
        return Some(0);
    }
    key.strip_prefix("generation:")?.parse().ok()
}

/// Stale copies one sweep resolves at most.
const SWEEP_LIMIT: u16 = 200;

/// Generations one copy tries to reserve before giving up for this run.
const MAX_RESERVATIONS: usize = 8;

/// The reason a row whose copy changed while it was being settled waits.
pub(super) const COPY_CHANGED: &str =
    "Its copy in Macro changed while it was being saved; plan again to retry it.";
/// A write that found another process holding its run; never shown, the
/// job stops as handed over.
pub(super) const SUPERSEDED: &str = "Another process is finishing this import.";
/// A Doc or file row reached the write without a copy target.
pub(super) const NO_TARGET: &str = "Macro could not save this item; plan again to retry it.";

/// The reason a row whose copy was made could not be marked imported.
pub const COPY_NOT_RECORDED: &str =
    "Its copy is in Macro, but Macro could not record it yet; the next run settles it.";
/// The reason a row waits on a copy in the user's trash.
pub(super) const IN_TRASH: &str =
    "Its earlier copy is in your trash; restore it, or empty the trash and plan again.";

/// What a failed row shows: Macro's own words for each kind of failure,
/// never Drive's text or a file's name.
pub(super) fn write_failure(error: &ImportError, row: &ImportEntity) -> &'static str {
    let ImportError::Drive(error) = error else {
        return match error {
            ImportError::NotReady(reason) => reason,
            ImportError::NotRolledOut(_) => {
                "The Google Drive import is not turned on for this account."
            }
            ImportError::SourceUnavailable(_) => {
                "Macro can't read Google Drive for this account right now."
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
