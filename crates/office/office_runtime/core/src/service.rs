//! Pure domain service orchestrating lazy v0 upgrade, full-parity export, live projection,
//! private document-scoped binary assets, and optimistic-concurrency CRDT edits across Word,
//! Slides, and Sheets.

use std::future::Future;

use documents_core::content::{DocumentContentLocation, DocumentContentState};
use entity_access_core::models::{
    EditAccessLevel, EntityAccessReceipt, EntityType, RequiredPermission, ViewAccessLevel,
};
use loro::{ExportMode, LoroDoc};
use macro_sync_service_jwt::DocumentPermissionToken;
use office_assets_core::{
    AssetDocumentScope, AsyncAssetBlobStore, OfficeAssetOrchestrator, StagedAssetStore,
    VerifiedAssetBlob, extract_package_binaries,
};
use opc_core::{AssetDescriptor, AssetStore, ContentType, EditSummary, OfficeEngine, Sha256Hex};
use sheets_core::{SheetsEngine, SheetsError};
use slides_core::{SlidesEngine, SlidesError};
use word_core::{WordEngine, WordError};

use crate::error::OfficeRuntimeError;
use crate::format::{OfficeFormat, has_unified_office_schema};
use crate::models::{
    AppliedOfficeEdit, ExportedOfficeFile, OfficeEditOp, OfficeProjection, OpenedOfficeDocument,
    ProjectedOfficeDocument, SyncedOfficeExport, UpgradeOutcome,
};
use crate::ports::{
    InitRoomOutcome, InlineComputeExecutor, LegacyArchiveBytes, LegacyArchiveStorePort,
    OfficeComputeExecutorPort, OfficeDocumentRecord, OfficeDocumentRepoPort, OfficeSyncRoomPort,
    RoomUpdateOutcome,
};

/// Maximum number of optimistic-concurrency attempts before returning
/// [`OfficeRuntimeError::ConflictBusy`].
pub const MAX_EDIT_ATTEMPTS: usize = 3;

/// Inbound service contract exposed by [`OfficeDocumentRuntime`] to transport adapters such as
/// `office_runtime_inbound`.
pub trait OfficeRuntimeService: Send + Sync {
    /// Returns the configured maximum per-asset upload/download byte limit.
    fn max_asset_bytes(&self) -> usize;

    /// Ensures the document is lazily upgraded into its live Loro room while keeping the v0
    /// S3 archive untouched.
    fn open_office_document(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<OpenedOfficeDocument, OfficeRuntimeError>> + Send;

    /// Builds a deterministic live [`ProjectedOfficeDocument`] from the document's collaborative
    /// room, preserving the document's file extension (such as `"xlsm"` vs `"xlsx"`).
    fn project_office_document(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<ProjectedOfficeDocument, OfficeRuntimeError>> + Send;

    /// Applies an atomic [`OfficeEditOp`] using bounded optimistic-concurrency retries.
    fn apply_office_edit(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        token: &DocumentPermissionToken,
        op: &OfficeEditOp,
        media_uploads: &[(Option<String>, ContentType, Vec<u8>)],
    ) -> impl Future<Output = Result<AppliedOfficeEdit, OfficeRuntimeError>> + Send;

    /// Fetches and verifies a private document-scoped binary asset by its 64-char hex SHA-256.
    fn get_office_asset(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
        blob_id: &str,
    ) -> impl Future<Output = Result<VerifiedAssetBlob, OfficeRuntimeError>> + Send;

    /// Validates and persists a non-empty private document-scoped binary asset.
    fn put_office_asset(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<AssetDescriptor, OfficeRuntimeError>> + Send;
}

/// Unified Office document runtime composing document metadata, strictly read-only v0 legacy
/// archive reads, Layer 1 Loro sync rooms, private document-scoped binary asset storage, and
/// a pluggable compute executor for CPU-bound engine work.
#[derive(Clone, Debug)]
pub struct OfficeDocumentRuntime<R, L, S, A, E = InlineComputeExecutor> {
    repo: R,
    legacy: L,
    sync: S,
    assets: OfficeAssetOrchestrator<A>,
    executor: E,
}

impl<R, L, S, A> OfficeDocumentRuntime<R, L, S, A, InlineComputeExecutor>
where
    R: OfficeDocumentRepoPort,
    L: LegacyArchiveStorePort,
    S: OfficeSyncRoomPort,
    A: AsyncAssetBlobStore,
{
    /// Constructs a new [`OfficeDocumentRuntime`] using [`InlineComputeExecutor`].
    pub fn new(repo: R, legacy: L, sync: S, assets: OfficeAssetOrchestrator<A>) -> Self {
        Self {
            repo,
            legacy,
            sync,
            assets,
            executor: InlineComputeExecutor,
        }
    }
}

impl<R, L, S, A, E> OfficeDocumentRuntime<R, L, S, A, E>
where
    R: OfficeDocumentRepoPort,
    L: LegacyArchiveStorePort,
    S: OfficeSyncRoomPort,
    A: AsyncAssetBlobStore,
    E: OfficeComputeExecutorPort,
{
    /// Constructs a new [`OfficeDocumentRuntime`] with a custom [`OfficeComputeExecutorPort`]
    /// (for example a bounded `tokio::task::spawn_blocking` executor in production services).
    pub fn with_executor(
        repo: R,
        legacy: L,
        sync: S,
        assets: OfficeAssetOrchestrator<A>,
        executor: E,
    ) -> Self {
        Self {
            repo,
            legacy,
            sync,
            assets,
            executor,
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

    /// Returns a reference to the compute executor port.
    pub fn executor(&self) -> &E {
        &self.executor
    }

    /// Returns the configured maximum per-asset byte limit.
    pub fn max_asset_bytes(&self) -> usize {
        self.assets.policy().max_asset_bytes()
    }

    /// Ensures a legacy `.docx`, `.pptx`, `.xlsx`, or `.xlsm` document is upgraded into its live
    /// Loro room without modifying or deleting the original v0 S3 archive.
    ///
    /// Assets are scoped by `document_id`, so this works identically for user-owned, team-owned,
    /// bot-owned, public-link, and internal callers.
    #[tracing::instrument(
        name = "office_runtime.ensure_upgraded",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn ensure_upgraded(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<UpgradeOutcome, OfficeRuntimeError> {
        let opened = self.open_office_document(access).await?;
        Ok(opened.outcome)
    }

    /// Opens an Office document, lazily upgrading legacy v0 archives on first open while
    /// preserving the immutable v0 S3 archive, and returns the upgrade outcome, format,
    /// preserved extension, and canonical `SyncService` content location.
    #[tracing::instrument(
        name = "office_runtime.open",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn open_office_document(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<OpenedOfficeDocument, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        let extension = format.export_extension_for_file_type(record.file_type.as_deref());
        let outcome = self
            .ensure_record_upgraded(&record, format)
            .await
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to ensure office document upgrade"
                );
            })?;
        Ok(OpenedOfficeDocument {
            outcome,
            format,
            extension,
            content_location: DocumentContentLocation::SyncService,
        })
    }

    /// Returns `(format, extension, room_version)` when the document is an Office document whose
    /// canonical content location is already `SyncService` and whose collaborative room reports
    /// a current version string. Used as a fast-path export cache check before fetching snapshots.
    #[tracing::instrument(
        name = "office_runtime.room_version_if_synced",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn room_version_if_synced(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Option<(OfficeFormat, &'static str, String)>, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        if record.content.location != Some(DocumentContentLocation::SyncService) {
            return Ok(None);
        }
        let extension = format.export_extension_for_file_type(record.file_type.as_deref());
        let Some(version) = self.sync.room_version(document_id).await? else {
            return Ok(None);
        };
        Ok(Some((format, extension, version)))
    }

    /// Exports a full-parity `.docx`, `.pptx`, `.xlsx`, or `.xlsm` package if the document is
    /// already backed by `DocumentContentLocation::SyncService` and its collaborative room uses
    /// the unified `office_runtime` schema.
    ///
    /// Returns [`SyncedOfficeExport::NotSynced`] when the document has not been upgraded to
    /// `SyncService`, and [`SyncedOfficeExport::LegacySchema`] when the room carries a
    /// pre-existing legacy schema (`docxMeta` / `pptxMeta`), allowing callers such as
    /// `GET /documents/{id}/export` to fall through cleanly without breaking legacy rooms.
    #[tracing::instrument(
        name = "office_runtime.export_synced_if_unified",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn export_synced_office_file_if_unified(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<SyncedOfficeExport, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        if record.content.location != Some(DocumentContentLocation::SyncService) {
            return Ok(SyncedOfficeExport::NotSynced);
        }

        let Some(room) = self.sync.read_current_state(document_id).await? else {
            return Ok(SyncedOfficeExport::NotSynced);
        };

        let snapshot = room.snapshot;
        let (doc, is_unified) = self
            .executor
            .run_blocking(move || {
                let doc = import_loro_snapshot(&snapshot)?;
                let unified = has_unified_office_schema(format, &doc);
                Ok((doc, unified))
            })
            .await?;

        if !is_unified {
            return Ok(SyncedOfficeExport::LegacySchema);
        }

        let scope = parse_document_scope(document_id)?;
        let staged = self.assets.prefetch_for_export(&scope, &doc).await?;
        let bytes = self
            .executor
            .run_blocking(move || export_with_engine(format, &doc, &staged))
            .await?;

        let extension = format.export_extension_for_file_type(record.file_type.as_deref());
        let content_type = format.export_content_type_for_file_type(record.file_type.as_deref());

        Ok(SyncedOfficeExport::Exported(ExportedOfficeFile {
            format,
            extension,
            content_type,
            bytes,
            version: room.version,
        }))
    }

    /// Exports a full-parity `.docx`, `.pptx`, `.xlsx`, or `.xlsm` package from the document's
    /// live collaborative room, lazily upgrading legacy documents first while preserving v0 bytes.
    #[tracing::instrument(
        name = "office_runtime.export",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn export_office_file(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<ExportedOfficeFile, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        self.ensure_record_upgraded(&record, format).await?;

        let room = self
            .sync
            .read_current_state(document_id)
            .await?
            .ok_or_else(|| {
                OfficeRuntimeError::InvalidRoomState(
                    "sync room not found after upgrade completed".to_owned(),
                )
            })?;

        let snapshot = room.snapshot;
        let doc = self
            .executor
            .run_blocking(move || import_loro_snapshot(&snapshot))
            .await?;

        let scope = parse_document_scope(document_id)?;
        let staged = self.assets.prefetch_for_export(&scope, &doc).await?;
        let bytes = self
            .executor
            .run_blocking(move || export_with_engine(format, &doc, &staged))
            .await?;

        let extension = format.export_extension_for_file_type(record.file_type.as_deref());
        let content_type = format.export_content_type_for_file_type(record.file_type.as_deref());

        Ok(ExportedOfficeFile {
            format,
            extension,
            content_type,
            bytes,
            version: room.version,
        })
    }

    /// Builds a deterministic live [`ProjectedOfficeDocument`] from the document's collaborative
    /// room, lazily upgrading legacy documents first while preserving v0 bytes and file extension.
    #[tracing::instrument(
        name = "office_runtime.project",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn project_office_document(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<ProjectedOfficeDocument, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        let extension = format.export_extension_for_file_type(record.file_type.as_deref());
        self.ensure_record_upgraded(&record, format).await?;

        let room = self
            .sync
            .read_current_state(document_id)
            .await?
            .ok_or_else(|| {
                OfficeRuntimeError::InvalidRoomState(
                    "sync room not found after upgrade completed".to_owned(),
                )
            })?;

        let snapshot = room.snapshot;
        let projection = self
            .executor
            .run_blocking(move || {
                let doc = import_loro_snapshot(&snapshot)?;
                project_with_engine(format, &doc)
            })
            .await?;

        Ok(ProjectedOfficeDocument {
            format,
            extension,
            projection,
        })
    }

    /// Applies an atomic [`OfficeEditOp`] against the live collaborative room using bounded
    /// optimistic-concurrency retries (`MAX_EDIT_ATTEMPTS = 3`).
    ///
    /// Any `media_uploads` (as well as any binary payload carried inside `op` itself, such as
    /// `ReplaceMediaAsset`) are pre-staged once under `document_id` via
    /// [`OfficeAssetOrchestrator::stage_blobs`] before entering the retry loop so 409 conflicts
    /// never re-upload the same blobs.
    #[tracing::instrument(
        name = "office_runtime.apply_edit",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn apply_office_edit(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        token: &DocumentPermissionToken,
        op: &OfficeEditOp,
        media_uploads: &[(Option<String>, ContentType, Vec<u8>)],
    ) -> Result<AppliedOfficeEdit, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        if op.format() != format {
            return Err(OfficeRuntimeError::UnsupportedFileType);
        }
        let extension = format.export_extension_for_file_type(record.file_type.as_deref());

        self.ensure_record_upgraded(&record, format).await?;

        let mut upload_items: Vec<(Option<String>, ContentType, Vec<u8>)> =
            Vec::with_capacity(media_uploads.len() + 1);
        upload_items.extend(media_uploads.iter().cloned());
        if let Some(embedded) = op.embedded_media_upload() {
            upload_items.push(embedded);
        }

        let scope = parse_document_scope(document_id)?;
        let mut staged = if upload_items.is_empty() {
            StagedAssetStore::new(self.assets.policy())
        } else {
            self.assets.stage_blobs(&scope, upload_items).await?
        };

        for _attempt in 0..MAX_EDIT_ATTEMPTS {
            let signed = self.sync.read_signed_state(document_id, token).await?;
            let snapshot = signed.snapshot;
            let op_owned = op.clone();
            let staged_for_attempt = staged;
            let (summary, delta, returned_staged) = self
                .executor
                .run_blocking(move || {
                    let mut staged_local = staged_for_attempt;
                    let doc = import_loro_snapshot(&snapshot)?;
                    let before_vv = doc.oplog_vv();
                    let summary = apply_edit_with_engine(&doc, &op_owned, &mut staged_local)?;
                    let delta = doc.export(ExportMode::updates(&before_vv)).map_err(|err| {
                        OfficeRuntimeError::InvalidRoomState(format!(
                            "failed to export incremental Loro update: {err}"
                        ))
                    })?;
                    Ok((summary, delta, staged_local))
                })
                .await?;
            staged = returned_staged;

            match self
                .sync
                .apply_signed_update(document_id, token, signed.revision, delta)
                .await?
            {
                RoomUpdateOutcome::Applied { revision } => {
                    return Ok(AppliedOfficeEdit {
                        format,
                        extension,
                        summary,
                        revision,
                    });
                }
                RoomUpdateOutcome::Conflict => continue,
            }
        }

        Err(OfficeRuntimeError::ConflictBusy)
    }

    /// Fetches a private document-scoped binary asset by its 64-character lowercase hex SHA-256
    /// `blob_id`, enforcing document view access and verifying SHA-256 integrity.
    #[tracing::instrument(
        name = "office_runtime.get_asset",
        skip_all,
        fields(document_id = %access.entity().entity_id)
    )]
    pub async fn get_office_asset(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
        blob_id: &str,
    ) -> Result<VerifiedAssetBlob, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let _ = self.load_office_record(document_id).await?;
        let scope = parse_document_scope(document_id)?;
        let sha256 = Sha256Hex::parse(blob_id)
            .map_err(|err| OfficeRuntimeError::InvalidAsset(err.to_string()))?;
        self.assets
            .get_asset_bytes(&scope, &sha256)
            .await
            .map_err(OfficeRuntimeError::from)
    }

    /// Validates and stores a non-empty private document-scoped binary asset under
    /// `office-assets/{document_id}/{sha256}`, enforcing document edit access and size limits.
    #[tracing::instrument(
        name = "office_runtime.put_asset",
        skip_all,
        fields(document_id = %access.entity().entity_id, byte_len = bytes.len())
    )]
    pub async fn put_office_asset(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<AssetDescriptor, OfficeRuntimeError> {
        let document_id = require_document_id(access)?;
        let _ = self.load_office_record(document_id).await?;
        let scope = parse_document_scope(document_id)?;
        if bytes.is_empty() {
            return Err(OfficeRuntimeError::InvalidAsset(
                "office asset payload must not be empty".to_owned(),
            ));
        }
        let parsed_ct = ContentType::parse(content_type.trim()).map_err(|err| {
            OfficeRuntimeError::InvalidAsset(format!("invalid Content-Type: {err}"))
        })?;
        self.assets
            .put_asset_bytes(&scope, bytes, &parsed_ct)
            .await
            .map_err(OfficeRuntimeError::from)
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
    ) -> Result<UpgradeOutcome, OfficeRuntimeError> {
        if record.content.state == DocumentContentState::Failed {
            return Err(OfficeRuntimeError::LegacyArchiveFailed(
                record.content.failure,
            ));
        }

        let document_id = &record.document_id;
        if self.sync.room_exists(document_id).await? {
            // Rooms written by older editors (`.docx` v1/v2, `.pptx` format 1/2, inline `b64:`
            // binaries) migrate in place via CAS update, so existing edits are preserved
            // without ever clobbering from S3 v0.
            let migrated = self.ensure_room_migrated(document_id, format).await?;
            if record.content.location == Some(DocumentContentLocation::SyncService)
                && record.content.state == DocumentContentState::Ready
            {
                return Ok(UpgradeOutcome::AlreadySynced);
            }
            // Guard against reconciling a room whose Postgres metadata still points to
            // `ObjectStorage`: only reconcile rooms that carry the unified Loro schema.
            if !migrated {
                self.verify_room_uses_unified_schema(document_id, format)
                    .await?;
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

        // Offload ZIP inflation and binary part extraction onto the bounded blocking executor so
        // Tokio async workers never inflate v0 archives inline. Upload all embedded binaries to
        // private document-scoped S3 BEFORE initializing the Loro room so no peer can ever observe
        // a dangling BlobRef.
        let scope = parse_document_scope(document_id)?;
        let policy = self.assets.policy();
        let (v0_bytes, binary_items) = self
            .executor
            .run_blocking(move || {
                let items = extract_package_binaries(&v0_bytes, policy)?;
                Ok((v0_bytes, items))
            })
            .await?;
        let staged = self.assets.stage_blobs(&scope, binary_items).await?;
        let staged_assets = staged.len();
        let snapshot = self
            .executor
            .run_blocking(move || {
                let mut staged_local = staged;
                let doc = import_with_engine(format, &v0_bytes, &mut staged_local)?;
                doc.export(ExportMode::Snapshot).map_err(|err| {
                    OfficeRuntimeError::InvalidRoomState(format!(
                        "failed to export initial Loro snapshot: {err}"
                    ))
                })
            })
            .await?;

        match self.sync.initialize_room(document_id, snapshot).await? {
            InitRoomOutcome::Initialized => {
                self.repo.mark_synced(document_id).await?;
                Ok(UpgradeOutcome::Upgraded {
                    format,
                    staged_assets,
                })
            }
            InitRoomOutcome::AlreadyExists => {
                if !self.ensure_room_migrated(document_id, format).await? {
                    self.verify_room_uses_unified_schema(document_id, format)
                        .await?;
                }
                self.repo.mark_synced(document_id).await?;
                Ok(UpgradeOutcome::AlreadySynced)
            }
        }
    }

    /// Migrates an existing room of a format whose older room layouts migrate in place,
    /// returning whether it did (the room is then known to be in the unified schema).
    async fn ensure_room_migrated(
        &self,
        document_id: &str,
        format: OfficeFormat,
    ) -> Result<bool, OfficeRuntimeError> {
        match format {
            OfficeFormat::Word => self.ensure_word_room_migrated_to_v3(document_id).await?,
            OfficeFormat::Slides => self.ensure_slides_room_migrated(document_id).await?,
            OfficeFormat::Sheets => return Ok(false),
        }
        Ok(true)
    }

    async fn ensure_word_room_migrated_to_v3(
        &self,
        document_id: &str,
    ) -> Result<(), OfficeRuntimeError> {
        let room = self
            .sync
            .read_current_state(document_id)
            .await?
            .ok_or_else(|| {
                OfficeRuntimeError::InvalidRoomState(
                    "sync room reported present but state snapshot was not found".to_owned(),
                )
            })?;
        let snapshot = room.snapshot;
        let policy = self.assets.policy();
        let initial_plan = self
            .executor
            .run_blocking(move || {
                let doc = import_loro_snapshot(&snapshot)?;
                crate::word_migration::inspect_word_room(&doc, policy)
            })
            .await?;

        match initial_plan {
            crate::word_migration::WordMigrationPlan::AlreadyV3 => return Ok(()),
            crate::word_migration::WordMigrationPlan::Unrecognized => {
                return Err(OfficeRuntimeError::LegacyRoomSchema);
            }
            crate::word_migration::WordMigrationPlan::V2InPlace { .. }
            | crate::word_migration::WordMigrationPlan::V1InPlace { .. } => {}
        }

        let scope = parse_document_scope(document_id)?;
        for _attempt in 0..MAX_EDIT_ATTEMPTS {
            let signed = self.sync.read_migration_state(document_id).await?;
            let snap_for_inspect = signed.snapshot.clone();
            let plan = self
                .executor
                .run_blocking(move || {
                    let doc = import_loro_snapshot(&snap_for_inspect)?;
                    crate::word_migration::inspect_word_room(&doc, policy)
                })
                .await?;

            let delta = match plan {
                crate::word_migration::WordMigrationPlan::AlreadyV3 => return Ok(()),
                crate::word_migration::WordMigrationPlan::Unrecognized => {
                    return Err(OfficeRuntimeError::LegacyRoomSchema);
                }
                crate::word_migration::WordMigrationPlan::V2InPlace { b64_parts } => {
                    let stage_items: Vec<(Option<String>, ContentType, Vec<u8>)> = b64_parts
                        .iter()
                        .map(|(k, ct, b)| (Some(k.clone()), ct.clone(), b.clone()))
                        .collect();
                    let staged = if stage_items.is_empty() {
                        StagedAssetStore::new(policy)
                    } else {
                        self.assets.stage_blobs(&scope, stage_items).await?
                    };
                    let snap = signed.snapshot;
                    self.executor
                        .run_blocking(move || {
                            let mut staged_local = staged;
                            let doc = import_loro_snapshot(&snap)?;
                            crate::word_migration::build_v2_migration_update(
                                &doc,
                                &b64_parts,
                                &mut staged_local,
                            )
                        })
                        .await?
                }
                crate::word_migration::WordMigrationPlan::V1InPlace { binary_parts } => {
                    let staged = if binary_parts.is_empty() {
                        StagedAssetStore::new(policy)
                    } else {
                        self.assets.stage_blobs(&scope, binary_parts).await?
                    };
                    let snap = signed.snapshot;
                    self.executor
                        .run_blocking(move || {
                            let mut staged_local = staged;
                            let doc = import_loro_snapshot(&snap)?;
                            crate::word_migration::build_v1_migration_update(
                                &doc,
                                &mut staged_local,
                            )
                        })
                        .await?
                }
            };

            match self
                .sync
                .apply_migration_update(document_id, signed.revision, delta)
                .await?
            {
                RoomUpdateOutcome::Applied { .. } => return Ok(()),
                RoomUpdateOutcome::Conflict => continue,
            }
        }

        Err(OfficeRuntimeError::ConflictBusy)
    }

    async fn verify_room_uses_unified_schema(
        &self,
        document_id: &str,
        format: OfficeFormat,
    ) -> Result<(), OfficeRuntimeError> {
        let room = self
            .sync
            .read_current_state(document_id)
            .await?
            .ok_or_else(|| {
                OfficeRuntimeError::InvalidRoomState(
                    "sync room reported present but state snapshot was not found".to_owned(),
                )
            })?;
        let snapshot = room.snapshot;
        let is_unified = self
            .executor
            .run_blocking(move || {
                let doc = import_loro_snapshot(&snapshot)?;
                Ok(has_unified_office_schema(format, &doc))
            })
            .await?;
        if !is_unified {
            return Err(OfficeRuntimeError::LegacyRoomSchema);
        }
        Ok(())
    }
}

impl<R, L, S, A, E> OfficeRuntimeService for OfficeDocumentRuntime<R, L, S, A, E>
where
    R: OfficeDocumentRepoPort,
    L: LegacyArchiveStorePort,
    S: OfficeSyncRoomPort,
    A: AsyncAssetBlobStore,
    E: OfficeComputeExecutorPort,
{
    fn max_asset_bytes(&self) -> usize {
        OfficeDocumentRuntime::max_asset_bytes(self)
    }

    fn open_office_document(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<OpenedOfficeDocument, OfficeRuntimeError>> + Send {
        OfficeDocumentRuntime::open_office_document(self, access)
    }

    fn project_office_document(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<ProjectedOfficeDocument, OfficeRuntimeError>> + Send {
        OfficeDocumentRuntime::project_office_document(self, access)
    }

    fn apply_office_edit(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        token: &DocumentPermissionToken,
        op: &OfficeEditOp,
        media_uploads: &[(Option<String>, ContentType, Vec<u8>)],
    ) -> impl Future<Output = Result<AppliedOfficeEdit, OfficeRuntimeError>> + Send {
        OfficeDocumentRuntime::apply_office_edit(self, access, token, op, media_uploads)
    }

    fn get_office_asset(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
        blob_id: &str,
    ) -> impl Future<Output = Result<VerifiedAssetBlob, OfficeRuntimeError>> + Send {
        OfficeDocumentRuntime::get_office_asset(self, access, blob_id)
    }

    fn put_office_asset(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<AssetDescriptor, OfficeRuntimeError>> + Send {
        OfficeDocumentRuntime::put_office_asset(self, access, content_type, bytes)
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

fn parse_document_scope(document_id: &str) -> Result<AssetDocumentScope, OfficeRuntimeError> {
    AssetDocumentScope::parse(document_id)
        .map_err(|err| OfficeRuntimeError::InvalidAsset(err.to_string()))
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
        OfficeEditOp::Word(word_op) => WordEngine::new()
            .apply_edit(doc, word_op, assets)
            .map_err(classify_word_edit_error),
        OfficeEditOp::Slides(slide_op) => SlidesEngine::new()
            .apply_edit(doc, slide_op, assets)
            .map_err(classify_slides_edit_error),
        OfficeEditOp::Sheets(sheet_op) => SheetsEngine::new()
            .apply_edit(doc, sheet_op, assets)
            .map_err(classify_sheets_edit_error),
    }
}

fn classify_word_edit_error(err: WordError) -> OfficeRuntimeError {
    match err {
        WordError::BlockNotFound(_) | WordError::AssetNotFound(_) => OfficeRuntimeError::NotFound,
        WordError::Validation(_)
        | WordError::DuplicateBlockId(_)
        | WordError::BlockIndexOutOfBounds { .. }
        | WordError::InvalidHeadingLevel(_)
        | WordError::UnsupportedBlockOperation { .. }
        | WordError::CharOffsetOutOfBounds { .. } => {
            OfficeRuntimeError::InvalidRequest(err.to_string())
        }
        WordError::Opc(_)
        | WordError::Loro(_)
        | WordError::NotWordDocument { .. }
        | WordError::Xml { .. }
        | WordError::CorruptState(_) => OfficeRuntimeError::Word(err),
    }
}

fn classify_slides_edit_error(err: SlidesError) -> OfficeRuntimeError {
    match err {
        SlidesError::SlideNotFound(_)
        | SlidesError::ShapeNotFound { .. }
        | SlidesError::AssetNotFound(_) => OfficeRuntimeError::NotFound,
        SlidesError::Validation(_)
        | SlidesError::DuplicateSlideId(_)
        | SlidesError::SlideIndexOutOfBounds { .. }
        | SlidesError::ParagraphOutOfBounds { .. }
        | SlidesError::CharOffsetOutOfBounds { .. } => {
            OfficeRuntimeError::InvalidRequest(err.to_string())
        }
        SlidesError::Opc(_)
        | SlidesError::Loro(_)
        | SlidesError::NotPresentation { .. }
        | SlidesError::Xml { .. }
        | SlidesError::CorruptState(_) => OfficeRuntimeError::Slides(err),
    }
}

fn classify_sheets_edit_error(err: SheetsError) -> OfficeRuntimeError {
    match err {
        SheetsError::SheetNotFound(_) | SheetsError::AssetNotFound(_) => {
            OfficeRuntimeError::NotFound
        }
        SheetsError::Validation(_)
        | SheetsError::NotAWorksheet(_)
        | SheetsError::DuplicateSheetId(_)
        | SheetsError::DuplicateSheetName(_)
        | SheetsError::CannotDeleteLastSheet(_)
        | SheetsError::SheetIndexOutOfBounds { .. }
        | SheetsError::NonFiniteNumber(_) => OfficeRuntimeError::InvalidRequest(err.to_string()),
        SheetsError::Opc(_)
        | SheetsError::Loro(_)
        | SheetsError::NotWorkbook { .. }
        | SheetsError::Xml { .. }
        | SheetsError::CorruptState(_) => OfficeRuntimeError::Sheets(err),
    }
}

mod slides;

#[cfg(test)]
mod test;
