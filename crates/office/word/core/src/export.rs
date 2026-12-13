//! Pure, zero-I/O [`loro::LoroDoc`] → `.docx` export pipeline delegating OOXML assembly to
//! [`docx_engine::collab`] v3 + `opcAssets` with lossless `RawGuard` passthrough for untouched
//! XML parts.

use docx_engine::Document;
use docx_engine::collab::loro::read_state_with_assets;
use loro::LoroDoc;
use opc_core::{AssetStore, OpcPackage, PartPath};

use crate::error::WordError;
use crate::schema::{
    FIELD_HASH, FIELD_RAW, GUARD_KEY_MAIN, GUARD_KEY_TYPES, GUARD_PREFIX_PART, GUARD_PREFIX_RELS,
    GUARDS_CONTAINER, document_canonical_hash, find_main_part, map_docx_error, part_canonical_hash,
    read_opt_map, read_opt_string, rels_canonical_hash, types_canonical_hash,
};

/// Exports a canonical v3 [`LoroDoc`] back into valid `.docx` archive bytes.
///
/// Materializes every offloaded binary part from `opcAssets` via [`AssetStore`] with SHA-256 and
/// byte-length verification, delegates full OOXML assembly to `docx_engine`, and restores
/// unmodified guarded XML parts (`[Content_Types].xml`, `.rels`, split notes, and unmodified
/// main document XML) byte-for-byte via `wordGuards`.
pub fn export_docx(doc: &LoroDoc, assets: &dyn AssetStore) -> Result<Vec<u8>, WordError> {
    let state = read_state_with_assets(doc).map_err(map_docx_error)?;
    let main_part = find_main_part(&state.parts)?;

    let docx =
        Document::from_collab_state_with_assets(&state, 0, assets).map_err(map_docx_error)?;
    let saved = docx.save().map_err(map_docx_error)?;

    let guards = doc.get_map(GUARDS_CONTAINER);
    if guards.is_empty() {
        return Ok(saved);
    }

    let mut pkg = OpcPackage::open(&saved)?;
    let mut restored_any = false;

    // 1. Restore [Content_Types].xml verbatim if wordTypes is untouched.
    if let Some(raw_ct) = clean_guard(
        &guards,
        GUARD_KEY_TYPES,
        types_canonical_hash(&state.types).as_str(),
    ) {
        pkg.write_part(PartPath::content_types(), raw_ct.into_bytes(), None)?;
        restored_any = true;
    }

    // 2. Restore main document part verbatim if shell + wordBlocks are untouched.
    let shell = state
        .parts
        .get(main_part.as_str())
        .map(String::as_str)
        .unwrap_or_default();
    if let Some(raw_main) = clean_guard(
        &guards,
        GUARD_KEY_MAIN,
        document_canonical_hash(shell, &state.blocks).as_str(),
    ) {
        pkg.write_part(main_part, raw_main.into_bytes(), None)?;
        restored_any = true;
    }

    // 3. Restore unmodified .rels parts and split notes parts verbatim.
    let mut guard_keys: Vec<String> = guards.keys().map(|k| k.to_string()).collect();
    guard_keys.sort();
    for key in guard_keys {
        if let Some(rels_part) = key.strip_prefix(GUARD_PREFIX_RELS) {
            let expected = rels_canonical_hash(&state.rels, rels_part);
            if let Some(raw) = clean_guard(&guards, &key, expected.as_str()) {
                let path = PartPath::parse(rels_part)?;
                pkg.write_part(path, raw.into_bytes(), None)?;
                restored_any = true;
            }
        } else if let Some(part) = key.strip_prefix(GUARD_PREFIX_PART) {
            let expected = part_canonical_hash(&state.parts, part);
            if let Some(raw) = clean_guard(&guards, &key, expected.as_str()) {
                let path = PartPath::parse(part)?;
                pkg.write_part(path, raw.into_bytes(), None)?;
                restored_any = true;
            }
        }
    }

    if !restored_any {
        return Ok(saved);
    }

    Ok(pkg.save()?)
}

fn clean_guard(guards: &loro::LoroMap, key: &str, current_hash: &str) -> Option<String> {
    let entry = read_opt_map(guards, key)?;
    let stored_hash = read_opt_string(&entry, FIELD_HASH)?;
    if stored_hash != current_hash {
        return None;
    }
    read_opt_string(&entry, FIELD_RAW)
}
