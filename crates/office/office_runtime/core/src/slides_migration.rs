//! Idempotent server-side in-place migration of pre-existing `.pptx` collaborative rooms in
//! format 1 (whole shapes) or format 2 (rich-text bodies), with binary parts inline as `b64:`
//! in `pptxParts`, into canonical format 3 + `opcAssets`.
//!
//! The room is never rebuilt from the v0 archive: the engine reads the room as it is, rewrites
//! every part in format 3, and the difference is written back as one Loro update, so every
//! edit made in the room survives.

use loro::{ExportMode, LoroDoc};
use office_assets_core::{AssetPolicy, OfficeAssetError, StagedAssetStore};
use opc_core::ContentType;
use pptx_engine::collab::loro::{format, read_entries, write_changes};
use pptx_engine::collab::{CollabChange, Entries, assets};

use crate::error::OfficeRuntimeError;
use crate::format::{OfficeFormat, has_unified_office_schema};

/// Classification of an existing `.pptx` collaborative room during lazy upgrade.
pub(crate) enum SlidesMigrationPlan {
    /// The room is already in format 3 with no binary part inline.
    Current,
    /// The room is in an older format (or holds inline binaries): stage `pending` and write
    /// `changes` in place.
    InPlace {
        /// The room's entries the changes were computed against.
        entries: Entries,
        /// The changes that move the room to format 3 (pending assets not yet stored).
        changes: Vec<CollabChange>,
        /// The binary parts to stage before writing: `(part, content type, bytes)`.
        pending: Vec<(Option<String>, ContentType, Vec<u8>)>,
    },
    /// The room holds no `pptxMeta.format` (not a presentation room this engine wrote).
    Unrecognized,
}

/// Inspects an existing `.pptx` [`LoroDoc`] and produces its in-place migration plan, refusing
/// any binary part larger than `policy` allows.
pub(crate) fn inspect_slides_room(
    doc: &LoroDoc,
    policy: AssetPolicy,
) -> Result<SlidesMigrationPlan, OfficeRuntimeError> {
    if has_unified_office_schema(OfficeFormat::Slides, doc) {
        return Ok(SlidesMigrationPlan::Current);
    }
    if format(doc).is_none() {
        return Ok(SlidesMigrationPlan::Unrecognized);
    }

    let entries = read_entries(doc).map_err(invalid_room)?;
    let changes = assets::migration_changes(entries.clone()).map_err(invalid_room)?;
    let max_asset = policy.max_asset_bytes() as u64;
    let mut pending = Vec::new();
    for asset in assets::pending_assets(&entries, &changes) {
        let byte_len = asset.bytes.len() as u64;
        if byte_len > max_asset {
            return Err(OfficeRuntimeError::Asset(OfficeAssetError::TooLarge {
                byte_len,
                limit: max_asset,
            }));
        }
        pending.push((Some(asset.part), asset.content_type, asset.bytes));
    }
    Ok(SlidesMigrationPlan::InPlace {
        entries,
        changes,
        pending,
    })
}

/// Writes `changes` onto `doc` with every pending asset replaced by the descriptor `staged`
/// holds for it, commits, and returns the incremental Loro update.
pub(crate) fn build_slides_migration_update(
    doc: &LoroDoc,
    entries: &Entries,
    changes: Vec<CollabChange>,
    staged: &mut StagedAssetStore,
) -> Result<Vec<u8>, OfficeRuntimeError> {
    let before_vv = doc.oplog_vv();
    let changes = assets::offload(changes, entries, staged)
        .map_err(|err| OfficeRuntimeError::InvalidAsset(err.to_string()))?;
    write_changes(doc, &changes).map_err(invalid_room)?;
    doc.commit();
    doc.export(ExportMode::updates(&before_vv)).map_err(|err| {
        OfficeRuntimeError::InvalidRoomState(format!(
            "failed to export pptx format 3 migration Loro update: {err}"
        ))
    })
}

fn invalid_room(err: pptx_engine::Error) -> OfficeRuntimeError {
    OfficeRuntimeError::InvalidRoomState(format!("pptx room: {err}"))
}

#[cfg(test)]
mod test;
