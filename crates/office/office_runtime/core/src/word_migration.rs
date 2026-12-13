//! Idempotent server-side in-place migration of pre-existing `.docx` v1 (`docxBlocks`) and
//! v2 (`wordParts` with inline `b64:`) collaborative rooms into canonical v3 + `opcAssets`.

use std::collections::BTreeMap;

use base64::{Engine, engine::general_purpose::STANDARD};
use docx_engine::Document;
use docx_engine::collab::loro::{
    clear_v1_containers, format_version, read_v1_state, write_state_with_assets,
};
use docx_engine::collab::{FORMAT_VERSION, KEY_SEPARATOR, container};
use loro::{ExportMode, LoroDoc, LoroValue, ValueOrContainer};
use office_assets_core::{AssetPolicy, StagedAssetStore, extract_package_binaries};
use opc_core::{AssetStore, ContentType, PartPath};

use crate::error::OfficeRuntimeError;
use crate::format::{OfficeFormat, has_unified_office_schema};

/// Classification of an existing `.docx` collaborative room during lazy upgrade.
pub(crate) enum WordMigrationPlan {
    /// Room is already on canonical v3 with zero inline `b64:` entries.
    AlreadyV3,
    /// Room is v2 (or v3 with residual `b64:` entries): stage decoded binaries and migrate in-place.
    V2InPlace {
        /// `(wordParts key, resolved ContentType, raw decoded bytes)`.
        b64_parts: Vec<(String, ContentType, Vec<u8>)>,
    },
    /// Room is v1 (`docxBlocks`/`docxOrder`/`docxParts`): convert in-place via `Document::from_v1`.
    V1InPlace {
        /// Binary parts extracted from the v1 document ready for pre-staging.
        binary_parts: Vec<(Option<String>, ContentType, Vec<u8>)>,
    },
    /// Room lacks any recognized `docxMeta.formatVersion`.
    Unrecognized,
}

/// Inspects an existing `.docx` [`LoroDoc`] and produces its in-place migration plan.
pub(crate) fn inspect_word_room(
    doc: &LoroDoc,
    policy: AssetPolicy,
) -> Result<WordMigrationPlan, OfficeRuntimeError> {
    if has_unified_office_schema(OfficeFormat::Word, doc) {
        return Ok(WordMigrationPlan::AlreadyV3);
    }

    let Some(version) = format_version(doc) else {
        return Ok(WordMigrationPlan::Unrecognized);
    };

    if version >= 2.0 {
        let parts_map = doc.get_map(container::PARTS);
        if parts_map.is_empty() {
            return Ok(WordMigrationPlan::Unrecognized);
        }
        let types = read_string_map(&doc.get_map(container::TYPES));
        let max_asset = policy.max_asset_bytes() as u64;

        let mut keys: Vec<String> = parts_map.keys().map(|k| k.to_string()).collect();
        keys.sort();
        let mut b64_parts = Vec::new();
        for key in keys {
            let Some(ValueOrContainer::Value(LoroValue::String(val))) = parts_map.get(&key) else {
                continue;
            };
            let Some(encoded) = val.strip_prefix("b64:") else {
                continue;
            };
            let bytes = STANDARD.decode(encoded).map_err(|err| {
                OfficeRuntimeError::InvalidRoomState(format!(
                    "invalid base64 payload in wordParts `{key}`: {err}"
                ))
            })?;
            let byte_len = bytes.len() as u64;
            if byte_len > max_asset {
                return Err(OfficeRuntimeError::Asset(
                    office_assets_core::OfficeAssetError::TooLarge {
                        byte_len,
                        limit: max_asset,
                    },
                ));
            }
            let content_type = resolve_part_content_type(&key, &types);
            b64_parts.push((key, content_type, bytes));
        }
        return Ok(WordMigrationPlan::V2InPlace { b64_parts });
    }

    let v1 = read_v1_state(doc);
    if v1.parts.is_empty() {
        return Ok(WordMigrationPlan::Unrecognized);
    }
    let docx = Document::from_v1(&v1).map_err(|err| {
        OfficeRuntimeError::InvalidRoomState(format!("failed to decode v1 word room: {err}"))
    })?;
    let pkg_bytes = docx.save().map_err(|err| {
        OfficeRuntimeError::InvalidRoomState(format!("failed to assemble v1 word package: {err}"))
    })?;
    let binary_parts = extract_package_binaries(&pkg_bytes, policy)?;
    Ok(WordMigrationPlan::V1InPlace { binary_parts })
}

/// Applies an in-place v2 -> v3 migration directly onto `doc`, moving all `b64:` entries from
/// `wordParts` into `opcAssets` via `staged`, bumping `docxMeta.formatVersion = 3`, preserving
/// every user edit and `docxMarks`, and returning the incremental Loro delta update bytes.
pub(crate) fn build_v2_migration_update(
    doc: &LoroDoc,
    b64_parts: &[(String, ContentType, Vec<u8>)],
    staged: &mut StagedAssetStore,
) -> Result<Vec<u8>, OfficeRuntimeError> {
    let before_vv = doc.oplog_vv();
    let parts_map = doc.get_map(container::PARTS);
    let assets_map = doc.get_map(container::OPC_ASSETS);

    for (key, content_type, bytes) in b64_parts {
        let normalized_key = if key.starts_with('/') {
            key.clone()
        } else {
            format!("/{key}")
        };
        let canonical = PartPath::parse(&normalized_key).map_err(|err| {
            OfficeRuntimeError::InvalidRoomState(format!("invalid part path `{key}`: {err}"))
        })?;
        let descriptor = staged
            .put_asset(bytes, content_type)
            .map_err(|err| OfficeRuntimeError::InvalidAsset(err.to_string()))?;
        let json = serde_json::to_string(&descriptor).map_err(|err| {
            OfficeRuntimeError::InvalidRoomState(format!(
                "failed to serialize migrated asset descriptor: {err}"
            ))
        })?;
        assets_map
            .insert(canonical.as_str(), json.as_str())
            .map_err(|err| OfficeRuntimeError::InvalidRoomState(err.to_string()))?;
        parts_map
            .delete(key)
            .map_err(|err| OfficeRuntimeError::InvalidRoomState(err.to_string()))?;
    }

    doc.get_map(container::META)
        .insert("formatVersion", f64::from(FORMAT_VERSION))
        .map_err(|err| OfficeRuntimeError::InvalidRoomState(err.to_string()))?;
    doc.commit();

    doc.export(ExportMode::updates(&before_vv)).map_err(|err| {
        OfficeRuntimeError::InvalidRoomState(format!(
            "failed to export v2->v3 migration Loro update: {err}"
        ))
    })
}

/// Applies an in-place v1 -> v3 migration directly onto `doc`, clearing legacy v1 containers,
/// writing canonical v3 containers + `opcAssets` in one update, and returning the incremental
/// Loro delta bytes.
pub(crate) fn build_v1_migration_update(
    doc: &LoroDoc,
    staged: &mut StagedAssetStore,
) -> Result<Vec<u8>, OfficeRuntimeError> {
    let before_vv = doc.oplog_vv();
    let v1 = read_v1_state(doc);
    let docx = Document::from_v1(&v1).map_err(|err| {
        OfficeRuntimeError::InvalidRoomState(format!("failed to decode v1 word room: {err}"))
    })?;
    let state = docx.collab_state_with_assets(staged).map_err(|err| {
        OfficeRuntimeError::InvalidRoomState(format!(
            "failed to build v3 collab state from v1 word room: {err}"
        ))
    })?;
    clear_v1_containers(doc)
        .map_err(|err| OfficeRuntimeError::InvalidRoomState(err.to_string()))?;
    write_state_with_assets(doc, &state)
        .map_err(|err| OfficeRuntimeError::InvalidRoomState(err.to_string()))?;

    doc.export(ExportMode::updates(&before_vv)).map_err(|err| {
        OfficeRuntimeError::InvalidRoomState(format!(
            "failed to export v1->v3 migration Loro update: {err}"
        ))
    })
}

fn read_string_map(map: &loro::LoroMap) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    map.for_each(|k, v| {
        if let ValueOrContainer::Value(LoroValue::String(s)) = v {
            out.insert(k.to_owned(), s.to_string());
        }
    });
    out
}

fn resolve_part_content_type(part_key: &str, types: &BTreeMap<String, String>) -> ContentType {
    let normalized = if part_key.starts_with('/') {
        part_key.to_owned()
    } else {
        format!("/{part_key}")
    };
    let override_key = format!("override{KEY_SEPARATOR}{normalized}");
    if let Some(raw) = types.get(&override_key)
        && let Ok(ct) = ContentType::parse(raw)
    {
        return ct;
    }
    if let Some((_, ext)) = normalized.rsplit_once('.') {
        let default_key = format!("default{KEY_SEPARATOR}{}", ext.to_ascii_lowercase());
        if let Some(raw) = types.get(&default_key)
            && let Ok(ct) = ContentType::parse(raw)
        {
            return ct;
        }
    }
    ContentType::parse("application/octet-stream").expect("octet-stream is valid")
}

#[cfg(test)]
mod test;
