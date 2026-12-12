//! Pure domain service orchestrating lazy v0 upgrade, full-parity export, live projection,
//! and optimistic-concurrency CRDT edits across Word, Slides, and Sheets.

use documents_core::content::{DocumentContentLocation, DocumentContentState};
use entity_access_core::models::{
    EditAccessLevel, EntityAccessReceipt, EntityType, RequiredPermission, ViewAccessLevel,
};
use loro::{ExportMode, LoroDoc};
use macro_sync_service_jwt::DocumentPermissionToken;
use macro_user_id::user_id::MacroUserIdStr;
use office_assets_core::{AsyncAssetBlobStore, OfficeAssetOrchestrator, StagedAssetStore};
use opc_core::{AssetStore, ContentType, EditSummary, OfficeEngine};
use sheets_core::SheetsEngine;
use slides_core::SlidesEngine;
use word_core::WordEngine;

use crate::error::OfficeRuntimeError;
use crate::format::OfficeFormat;
use crate::models::{
    AppliedOfficeEdit, ExportedOfficeFile, OfficeEditOp, OfficeProjection, UpgradeOutcome,
};
use crate::ports::{
    InitRoomOutcome, LegacyArchiveBytes, LegacyArchiveStorePort, OfficeDocumentRecord,
    OfficeDocumentRepoPort, OfficeSyncRoomPort, RoomUpdateOutcome,
};

/// Maximum number of optimistic-concurrency attempts before returning
/// [`OfficeRuntimeError::ConflictBusy`].
pub const MAX_EDIT_ATTEMPTS: usize = 3;

/// Unified Office document runtime composing document metadata, strictly read-only v0 legacy
/// archive reads, Layer 1 Loro sync rooms, and `static_file_service`-backed binary asset staging.
#[derive(Clone, Debug)]
pub struct OfficeDocumentRuntime<R, L, S, A> {
    repo: R,
    legacy: L,
    sync: S,
    assets: OfficeAssetOrchestrator<A>,
}

impl<R, L, S, A> OfficeDocumentRuntime<R, L, S, A>
where
    R: OfficeDocumentRepoPort,
    L: LegacyArchiveStorePort,
    S: OfficeSyncRoomPort,
    A: AsyncAssetBlobStore,
{
    /// Constructs a new [`OfficeDocumentRuntime`] from its four ports/orchestrators.
    pub fn new(repo: R, legacy: L, sync: S, assets: OfficeAssetOrchestrator<A>) -> Self {
        Self {
            repo,
            legacy,
            sync,
            assets,
        }
    }

    /// Returns a reference to the document metadata repository port.
    pub fn repo(&self) -> &R {
        &self.repo
    }

    /// Returns a reference to the strictly read-only legacy archive store port.
    pub fn legacy(&self) -> &L {
        &self.legacy
    }

    /// Returns a reference to the Layer 1 collaborative room port.
    pub fn sync(&self) -> &S {
        &self.sync
    }

    /// Returns a reference to the Office binary asset orchestrator.
    pub fn assets(&self) -> &OfficeAssetOrchestrator<A> {
        &self.assets
    }

    /// Ensures a legacy `.docx`, `.pptx`, or `.xlsx` document is upgraded into its live Loro
    /// room without modifying or deleting the original v0 S3 archive.
    ///
    /// `actor` is the authenticated Macro user performing the operation and owns any offloaded
    /// binary blobs uploaded to `static_file_service`, supporting both user-owned and team-owned
    /// documents uniformly.
    #[tracing::instrument(
        name = "office_runtime.ensure_upgraded",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn ensure_upgraded(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
        actor: &MacroUserIdStr<'_>,
    ) -> Result<UpgradeOutcome, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        let outcome = self
            .ensure_record_upgraded(&record, format, actor)
            .await
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to ensure office document upgrade"
                );
            })?;
        Ok(outcome)
    }

    /// Exports a full-parity `.docx`, `.pptx`, or `.xlsx` package from the document's live
    /// collaborative room, lazily upgrading legacy documents first while preserving v0 bytes.
    #[tracing::instrument(
        name = "office_runtime.export",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn export_office_file(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
        actor: &MacroUserIdStr<'_>,
    ) -> Result<ExportedOfficeFile, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        self.ensure_record_upgraded(&record, format, actor).await?;

        let room = self
            .sync
            .read_current_state(document_id)
            .await?
            .ok_or_else(|| {
                OfficeRuntimeError::InvalidRoomState(
                    "sync room not found after upgrade completed".to_owned(),
                )
            })?;

        let doc = import_loro_snapshot(&room.snapshot)?;
        let staged = self.assets.prefetch_for_export(&doc).await?;
        let bytes = export_with_engine(format, &doc, &staged)?;

        Ok(ExportedOfficeFile {
            format,
            content_type: format.content_type(),
            bytes,
            version: room.version,
        })
    }

    /// Builds a deterministic live [`OfficeProjection`] from the document's collaborative room,
    /// lazily upgrading legacy documents first while preserving v0 bytes.
    #[tracing::instrument(
        name = "office_runtime.project",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn project_office_document(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
        actor: &MacroUserIdStr<'_>,
    ) -> Result<OfficeProjection, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        self.ensure_record_upgraded(&record, format, actor).await?;

        let room = self
            .sync
            .read_current_state(document_id)
            .await?
            .ok_or_else(|| {
                OfficeRuntimeError::InvalidRoomState(
                    "sync room not found after upgrade completed".to_owned(),
                )
            })?;

        let doc = import_loro_snapshot(&room.snapshot)?;
        project_with_engine(format, &doc)
    }

    /// Applies an atomic [`OfficeEditOp`] against the live collaborative room using bounded
    /// optimistic-concurrency retries (`MAX_EDIT_ATTEMPTS = 3`).
    ///
    /// Any `media_uploads` (as well as any binary payload carried inside `op` itself, such as
    /// `ReplaceMediaAsset`) are pre-staged once via [`OfficeAssetOrchestrator::stage_blobs`]
    /// before entering the retry loop so 409 conflicts never re-upload the same blobs.
    #[tracing::instrument(
        name = "office_runtime.apply_edit",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn apply_office_edit(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        actor: &MacroUserIdStr<'_>,
        token: &DocumentPermissionToken,
        op: &OfficeEditOp,
        media_uploads: &[(Option<String>, ContentType, Vec<u8>)],
    ) -> Result<AppliedOfficeEdit, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        if op.format() != format {
            return Err(OfficeRuntimeError::UnsupportedFileType);
        }

        self.ensure_record_upgraded(&record, format, actor).await?;

        let mut upload_items: Vec<(Option<String>, ContentType, Vec<u8>)> =
            Vec::with_capacity(media_uploads.len() + 1);
        upload_items.extend(media_uploads.iter().cloned());
        if let Some(embedded) = op.embedded_media_upload() {
            upload_items.push(embedded);
        }

        let mut staged = if upload_items.is_empty() {
            StagedAssetStore::new(self.assets.policy())
        } else {
            self.assets.stage_blobs(actor, upload_items).await?
        };

        for _attempt in 0..MAX_EDIT_ATTEMPTS {
            let signed = self.sync.read_signed_state(document_id, token).await?;
            let doc = import_loro_snapshot(&signed.snapshot)?;
            let before_vv = doc.oplog_vv();
            let summary = apply_edit_with_engine(&doc, op, &mut staged)?;
            let delta = doc.export(ExportMode::updates(&before_vv)).map_err(|err| {
                OfficeRuntimeError::InvalidRoomState(format!(
                    "failed to export incremental Loro update: {err}"
                ))
            })?;

            match self
                .sync
                .apply_signed_update(document_id, token, signed.revision, delta)
                .await?
            {
                RoomUpdateOutcome::Applied { revision } => {
                    return Ok(AppliedOfficeEdit {
                        format,
                        summary,
                        revision,
                    });
                }
                RoomUpdateOutcome::Conflict => continue,
            }
        }

        Err(OfficeRuntimeError::ConflictBusy)
    }

    async fn load_office_record(
        &self,
        document_id: &str,
    ) -> Result<(OfficeDocumentRecord, OfficeFormat), OfficeRuntimeError> {
        let record = self
            .repo
            .get_document(document_id)
            .await?
            .ok_or(OfficeRuntimeError::NotFound)?;
        let format = record
            .file_type
            .as_deref()
            .and_then(OfficeFormat::from_file_type_str)
            .ok_or(OfficeRuntimeError::UnsupportedFileType)?;
        Ok((record, format))
    }

    async fn ensure_record_upgraded(
        &self,
        record: &OfficeDocumentRecord,
        format: OfficeFormat,
        actor: &MacroUserIdStr<'_>,
    ) -> Result<UpgradeOutcome, OfficeRuntimeError> {
        if record.content.state == DocumentContentState::Failed {
            return Err(OfficeRuntimeError::LegacyArchiveFailed(
                record.content.failure,
            ));
        }

        let document_id = &record.document_id;
        if self.sync.room_exists(document_id).await? {
            if record.content.location == Some(DocumentContentLocation::SyncService)
                && record.content.state == DocumentContentState::Ready
            {
                return Ok(UpgradeOutcome::AlreadySynced);
            }
            self.repo.mark_synced(document_id).await?;
            return Ok(UpgradeOutcome::MetadataReconciled);
        }

        // Never fall back to re-importing the immutable v0 S3 archive for a document whose
        // metadata already points to SyncService: doing so would silently clobber post-upgrade
        // collaborative edits if the room is temporarily missing or pending initialization.
        if record.content.location == Some(DocumentContentLocation::SyncService) {
            if record.content.state == DocumentContentState::Pending {
                return Err(OfficeRuntimeError::LegacyArchivePending);
            }
            return Err(OfficeRuntimeError::InvalidRoomState(
                "document metadata points to SyncService but collaborative room does not exist"
                    .to_owned(),
            ));
        }

        let v0_bytes = match self.legacy.read_legacy_archive(record, format).await? {
            LegacyArchiveBytes::Ready(bytes) => bytes,
            LegacyArchiveBytes::Pending => return Err(OfficeRuntimeError::LegacyArchivePending),
            LegacyArchiveBytes::Missing => return Err(OfficeRuntimeError::LegacyArchiveMissing),
        };

        // Upload all embedded binaries to static_file_service BEFORE initializing the Loro room
        // so no peer can ever observe a dangling BlobRef.
        let mut staged = self.assets.stage_package_binaries(actor, &v0_bytes).await?;
        let staged_assets = staged.len();
        let doc = import_with_engine(format, &v0_bytes, &mut staged)?;
        let snapshot = doc.export(ExportMode::Snapshot).map_err(|err| {
            OfficeRuntimeError::InvalidRoomState(format!(
                "failed to export initial Loro snapshot: {err}"
            ))
        })?;

        match self.sync.initialize_room(document_id, snapshot).await? {
            InitRoomOutcome::Initialized => {
                self.repo.mark_synced(document_id).await?;
                Ok(UpgradeOutcome::Upgraded {
                    format,
                    staged_assets,
                })
            }
            InitRoomOutcome::AlreadyExists => {
                self.repo.mark_synced(document_id).await?;
                Ok(UpgradeOutcome::AlreadySynced)
            }
        }
    }
}

fn require_document_id<T: RequiredPermission>(
    access: &EntityAccessReceipt<T>,
) -> Result<&str, OfficeRuntimeError> {
    if access.entity().entity_type != EntityType::Document {
        return Err(OfficeRuntimeError::Unauthorized);
    }
    Ok(&access.entity().entity_id)
}

fn import_loro_snapshot(snapshot: &[u8]) -> Result<LoroDoc, OfficeRuntimeError> {
    let doc = LoroDoc::new();
    doc.import(snapshot).map_err(|err| {
        OfficeRuntimeError::InvalidRoomState(format!("failed to import Loro room snapshot: {err}"))
    })?;
    Ok(doc)
}

fn import_with_engine(
    format: OfficeFormat,
    package_bytes: &[u8],
    assets: &mut dyn AssetStore,
) -> Result<LoroDoc, OfficeRuntimeError> {
    match format {
        OfficeFormat::Word => Ok(WordEngine::new().import(package_bytes, assets)?),
        OfficeFormat::Slides => Ok(SlidesEngine::new().import(package_bytes, assets)?),
        OfficeFormat::Sheets => Ok(SheetsEngine::new().import(package_bytes, assets)?),
    }
}

fn export_with_engine(
    format: OfficeFormat,
    doc: &LoroDoc,
    assets: &dyn AssetStore,
) -> Result<Vec<u8>, OfficeRuntimeError> {
    match format {
        OfficeFormat::Word => Ok(WordEngine::new().export(doc, assets)?),
        OfficeFormat::Slides => Ok(SlidesEngine::new().export(doc, assets)?),
        OfficeFormat::Sheets => Ok(SheetsEngine::new().export(doc, assets)?),
    }
}

fn project_with_engine(
    format: OfficeFormat,
    doc: &LoroDoc,
) -> Result<OfficeProjection, OfficeRuntimeError> {
    match format {
        OfficeFormat::Word => Ok(OfficeProjection::Word(WordEngine::new().project(doc)?)),
        OfficeFormat::Slides => Ok(OfficeProjection::Slides(SlidesEngine::new().project(doc)?)),
        OfficeFormat::Sheets => Ok(OfficeProjection::Sheets(SheetsEngine::new().project(doc)?)),
    }
}

fn apply_edit_with_engine(
    doc: &LoroDoc,
    op: &OfficeEditOp,
    assets: &mut dyn AssetStore,
) -> Result<EditSummary, OfficeRuntimeError> {
    match op {
        OfficeEditOp::Word(word_op) => Ok(WordEngine::new().apply_edit(doc, word_op, assets)?),
        OfficeEditOp::Slides(slide_op) => {
            Ok(SlidesEngine::new().apply_edit(doc, slide_op, assets)?)
        }
        OfficeEditOp::Sheets(sheet_op) => {
            Ok(SheetsEngine::new().apply_edit(doc, sheet_op, assets)?)
        }
    }
}

#[cfg(test)]
mod test;
