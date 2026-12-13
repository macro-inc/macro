//! `.pptx` paths of [`OfficeDocumentRuntime`]: the in-place migration of rooms in an older
//! format, and engine edits (`pptx_engine::EditOp` batches, AI tools) applied to the live room
//! with the bounded optimistic-concurrency loop.

use entity_access_core::models::{EditAccessLevel, EntityAccessReceipt};
use loro::{ExportMode, LoroDoc};
use macro_sync_service_jwt::DocumentPermissionToken;
use office_assets_core::{AsyncAssetBlobStore, StagedAssetStore};
use opc_core::{AssetDescriptor, ContentType};
use pptx_engine::Presentation;
use pptx_engine::collab::loro::{read_entries, write_changes};
use pptx_engine::collab::{CollabChange, Entries, assets};

use super::{
    MAX_EDIT_ATTEMPTS, OfficeDocumentRuntime, import_loro_snapshot, parse_document_scope,
    require_document_id,
};
use crate::error::OfficeRuntimeError;
use crate::format::OfficeFormat;
use crate::models::AppliedPresentationEdit;
use crate::ports::{
    LegacyArchiveStorePort, OfficeComputeExecutorPort, OfficeDocumentRepoPort, OfficeSyncRoomPort,
    RoomUpdateOutcome,
};
use crate::slides_migration::{
    SlidesMigrationPlan, build_slides_migration_update, inspect_slides_room,
};

/// Binary parts an edit loads into the engine: everything but audio and video, which no edit
/// reads and which can be large.
fn hydrated(descriptor: &AssetDescriptor) -> bool {
    let media = descriptor.content_type.media_type();
    !(media.starts_with("audio/") || media.starts_with("video/"))
}

fn presentation_error(err: pptx_engine::Error) -> OfficeRuntimeError {
    OfficeRuntimeError::InvalidRoomState(format!("pptx room: {err}"))
}

/// A seed for the engine's new part names and ids, unique to this attempt, so they never
/// collide with what a concurrent peer adds.
fn peer_seed() -> u64 {
    let id = uuid::Uuid::new_v4().as_u128();
    (id >> 64) as u64 ^ id as u64
}

/// One attempt's engine work: the room, the edited presentation, and what changed.
struct EditedRoom<T> {
    doc: LoroDoc,
    entries: Entries,
    presentation: Presentation,
    value: T,
    changes: Vec<CollabChange>,
    pending: Vec<(Option<String>, ContentType, Vec<u8>)>,
}

impl<R, L, S, A, E> OfficeDocumentRuntime<R, L, S, A, E>
where
    R: OfficeDocumentRepoPort,
    L: LegacyArchiveStorePort,
    S: OfficeSyncRoomPort,
    A: AsyncAssetBlobStore,
    E: OfficeComputeExecutorPort,
{
    /// Applies `edit` to the document's live presentation (lazily upgrading it first) and
    /// writes what it changed into the room, retrying up to [`MAX_EDIT_ATTEMPTS`] times when
    /// another writer got in first. Binary parts the edit adds are stored privately and named
    /// in `opcAssets`; nothing is written back to the v0 archive.
    ///
    /// `edit` runs once per attempt against the room as it is then; its error (for example
    /// [`OfficeRuntimeError::InvalidRequest`] for a rejected operation) is returned as is.
    #[tracing::instrument(
        name = "office_runtime.apply_presentation_edit",
        skip_all,
        fields(document_id = %access.entity().entity_id, attempts = tracing::field::Empty)
    )]
    pub async fn apply_presentation_edit<T, F>(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        token: &DocumentPermissionToken,
        edit: F,
    ) -> Result<AppliedPresentationEdit<T>, OfficeRuntimeError>
    where
        T: Send + 'static,
        F: Fn(&mut Presentation) -> Result<T, OfficeRuntimeError> + Clone + Send + Sync + 'static,
    {
        let document_id = require_document_id(access)?;
        let (record, format) = self.load_office_record(document_id).await?;
        if format != OfficeFormat::Slides {
            return Err(OfficeRuntimeError::UnsupportedFileType);
        }
        self.ensure_record_upgraded(&record, format).await?;
        let scope = parse_document_scope(document_id)?;

        for attempt in 1..=MAX_EDIT_ATTEMPTS {
            tracing::Span::current().record("attempts", attempt);
            let signed = self.sync.read_signed_state(document_id, token).await?;

            // The bytes the engine needs come from private storage before it opens the room.
            let snapshot = signed.snapshot.clone();
            let descriptors = self
                .executor
                .run_blocking(move || {
                    let doc = import_loro_snapshot(&snapshot)?;
                    let entries = read_entries(&doc).map_err(presentation_error)?;
                    stored_descriptors(&entries)
                })
                .await?;
            let fetched = self
                .assets
                .prefetch_descriptors(&scope, &descriptors)
                .await?;

            let snapshot = signed.snapshot;
            let edit_for_attempt = edit.clone();
            let edited = self
                .executor
                .run_blocking(move || edit_room(&snapshot, &fetched, edit_for_attempt))
                .await?;

            // Binary parts the edit added are stored before anything names them.
            let EditedRoom {
                doc,
                entries,
                presentation,
                value,
                changes,
                pending,
            } = edited;
            let mut staged = if pending.is_empty() {
                StagedAssetStore::new(self.assets.policy())
            } else {
                self.assets.stage_blobs(&scope, pending).await?
            };
            let (delta, presentation, value) = self
                .executor
                .run_blocking(move || {
                    let before = doc.oplog_vv();
                    let changes = assets::offload(changes, &entries, &mut staged)
                        .map_err(|err| OfficeRuntimeError::InvalidAsset(err.to_string()))?;
                    write_changes(&doc, &changes).map_err(presentation_error)?;
                    doc.commit();
                    let delta = doc.export(ExportMode::updates(&before)).map_err(|err| {
                        OfficeRuntimeError::InvalidRoomState(format!(
                            "failed to export incremental Loro update: {err}"
                        ))
                    })?;
                    Ok((delta, presentation, value))
                })
                .await?;

            match self
                .sync
                .apply_signed_update(document_id, token, signed.revision, delta)
                .await?
            {
                RoomUpdateOutcome::Applied { revision } => {
                    return Ok(AppliedPresentationEdit {
                        value,
                        presentation,
                        revision,
                    });
                }
                RoomUpdateOutcome::Conflict => continue,
            }
        }

        Err(OfficeRuntimeError::ConflictBusy)
    }

    /// Moves an existing `.pptx` room in an older format to format 3 in place (never from the
    /// v0 archive), staging its inline binaries privately first.
    pub(super) async fn ensure_slides_room_migrated(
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
        let policy = self.assets.policy();
        let snapshot = room.snapshot;
        let initial_plan = self
            .executor
            .run_blocking(move || {
                let doc = import_loro_snapshot(&snapshot)?;
                inspect_slides_room(&doc, policy)
            })
            .await?;
        match initial_plan {
            SlidesMigrationPlan::Current => return Ok(()),
            SlidesMigrationPlan::Unrecognized => return Err(OfficeRuntimeError::LegacyRoomSchema),
            SlidesMigrationPlan::InPlace { .. } => {}
        }

        let scope = parse_document_scope(document_id)?;
        for _attempt in 0..MAX_EDIT_ATTEMPTS {
            let signed = self.sync.read_migration_state(document_id).await?;
            let snapshot = signed.snapshot.clone();
            let plan = self
                .executor
                .run_blocking(move || {
                    let doc = import_loro_snapshot(&snapshot)?;
                    inspect_slides_room(&doc, policy)
                })
                .await?;
            let (entries, changes, pending) = match plan {
                SlidesMigrationPlan::Current => return Ok(()),
                SlidesMigrationPlan::Unrecognized => {
                    return Err(OfficeRuntimeError::LegacyRoomSchema);
                }
                SlidesMigrationPlan::InPlace {
                    entries,
                    changes,
                    pending,
                } => (entries, changes, pending),
            };
            let mut staged = if pending.is_empty() {
                StagedAssetStore::new(policy)
            } else {
                self.assets.stage_blobs(&scope, pending).await?
            };
            let snapshot = signed.snapshot;
            let delta = self
                .executor
                .run_blocking(move || {
                    let doc = import_loro_snapshot(&snapshot)?;
                    build_slides_migration_update(&doc, &entries, changes, &mut staged)
                })
                .await?;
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
}

/// The stored descriptors of the binary parts an edit loads (see [`hydrated`]).
fn stored_descriptors(entries: &Entries) -> Result<Vec<AssetDescriptor>, OfficeRuntimeError> {
    let mut out = Vec::new();
    for (name, value) in entries.map(pptx_engine::collab::container::OPC_ASSETS) {
        if assets::is_pending(value) {
            continue;
        }
        let descriptor: AssetDescriptor = serde_json::from_str(value).map_err(|err| {
            OfficeRuntimeError::InvalidRoomState(format!(
                "invalid asset descriptor for `{name}`: {err}"
            ))
        })?;
        if hydrated(&descriptor) {
            out.push(descriptor);
        }
    }
    Ok(out)
}

/// Opens the room's presentation with the `fetched` binary parts, applies `edit`, and collects
/// the changes it made and the binary parts to store.
fn edit_room<T, F>(
    snapshot: &[u8],
    fetched: &StagedAssetStore,
    edit: F,
) -> Result<EditedRoom<T>, OfficeRuntimeError>
where
    F: Fn(&mut Presentation) -> Result<T, OfficeRuntimeError>,
{
    let doc = import_loro_snapshot(snapshot)?;
    let entries = read_entries(&doc).map_err(presentation_error)?;
    let raw = assets::resolve(&entries, fetched, hydrated).map_err(presentation_error)?;
    let mut presentation =
        Presentation::from_entries_with_raw_assets(entries.clone(), peer_seed(), &raw)
            .map_err(presentation_error)?;
    let value = edit(&mut presentation)?;
    let changes = presentation.collab_changes().map_err(presentation_error)?;
    let pending = assets::pending_assets(&entries, &changes)
        .into_iter()
        .map(|asset| (Some(asset.part), asset.content_type, asset.bytes))
        .collect();
    Ok(EditedRoom {
        doc,
        entries,
        presentation,
        value,
        changes,
        pending,
    })
}
