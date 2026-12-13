//! Pure, zero-I/O [`loro::LoroDoc`] → `.pptx` export pipeline delegating OOXML assembly to
//! [`pptx_engine::collab`] Format 3 + `opcAssets` with lossless `RawGuard` passthrough for
//! untouched XML parts.

use std::collections::BTreeMap;

use loro::LoroDoc;
use opc_core::{
    AssetDescriptor, AssetError, AssetStore, BlobRef, ContentType, OpcError, OpcPackage, PartPath,
    RelSource, Sha256Hex,
};
use pptx_engine::collab::{assets as pptx_assets, container};

use crate::error::SlidesError;
use crate::schema::{
    FIELD_HASH, FIELD_RAW, GUARD_KEY_MAIN, GUARD_KEY_TYPES, GUARD_PREFIX_RELS, GUARD_PREFIX_SLIDE,
    GUARDS_CONTAINER, find_main_part, map_pptx_error, presentation_canonical_hash, read_opt_map,
    read_opt_string, rels_canonical_hash, slide_canonical_hash, types_canonical_hash,
};

/// Exports a canonical Format 3 [`LoroDoc`] back into valid `.pptx` archive bytes.
///
/// Materializes every offloaded binary part from `opcAssets` via [`AssetStore`] with SHA-256 and
/// byte-length verification, delegates full OOXML assembly to `pptx_engine`, and restores
/// unmodified guarded XML parts (`[Content_Types].xml`, `.rels`, `presentation.xml`, and
/// untouched slide XML) byte-for-byte via `slidesGuards`.
pub fn export_pptx(doc: &LoroDoc, assets: &dyn AssetStore) -> Result<Vec<u8>, SlidesError> {
    let entries = pptx_engine::collab::loro::read_entries(doc).map_err(map_pptx_error)?;
    if !entries.is_seeded() {
        return Err(SlidesError::CorruptState(
            "missing pptxMeta.format in slides room".to_owned(),
        ));
    }

    // Pre-resolve and verify every offloaded asset once so typed `AssetError` variants
    // (`NotFound`, `HashMismatch`, `LengthMismatch`) surface cleanly without stringification.
    let mut cached_blobs: BTreeMap<BlobRef, Vec<u8>> = BTreeMap::new();
    for (part_name, value) in entries.map(container::OPC_ASSETS) {
        if pptx_assets::is_pending(value) {
            return Err(SlidesError::CorruptState(format!(
                "unflushed pending asset in opcAssets for `{part_name}`"
            )));
        }
        let desc: AssetDescriptor = serde_json::from_str(value).map_err(|err| {
            SlidesError::CorruptState(format!("invalid asset descriptor for `{part_name}`: {err}"))
        })?;
        let bytes = assets
            .get_asset(&desc.blob_ref, &desc.sha256)
            .map_err(OpcError::Asset)?;
        if bytes.len() as u64 != desc.byte_len {
            return Err(SlidesError::Opc(OpcError::Asset(
                AssetError::LengthMismatch {
                    blob_ref: desc.blob_ref,
                    expected: desc.byte_len,
                    actual: bytes.len() as u64,
                },
            )));
        }
        cached_blobs.insert(desc.blob_ref, bytes);
    }

    let cached_store = CachedAssetStore {
        blobs: cached_blobs,
    };
    let saved = pptx_assets::export_package(&entries, &cached_store).map_err(map_pptx_error)?;

    let guards = doc.get_map(GUARDS_CONTAINER);
    if guards.is_empty() {
        return Ok(saved);
    }

    let mut pkg = OpcPackage::open(&saved)?;
    let mut restored_any = false;

    // 1. Restore [Content_Types].xml verbatim if pptxTypes is untouched.
    if let Some(raw_ct) = clean_guard(
        &guards,
        GUARD_KEY_TYPES,
        types_canonical_hash(&entries).as_str(),
    ) {
        pkg.write_part(PartPath::content_types(), raw_ct.into_bytes(), None)?;
        restored_any = true;
    }

    // 2. Restore main presentation part verbatim if frame + slides + order + main rels are untouched.
    if let Ok(main_part) = find_main_part(&entries)
        && pkg.has_part(&main_part)
        && let Some(raw_main) = clean_guard(
            &guards,
            GUARD_KEY_MAIN,
            presentation_canonical_hash(&entries, main_part.as_str()).as_str(),
        )
    {
        pkg.write_part(main_part, raw_main.into_bytes(), None)?;
        restored_any = true;
    }

    // 3. Restore unmodified .rels parts and slide parts verbatim.
    let mut guard_keys: Vec<String> = guards.keys().map(|k| k.to_string()).collect();
    guard_keys.sort();
    for key in guard_keys {
        if let Some(rels_part) = key.strip_prefix(GUARD_PREFIX_RELS) {
            let Ok(path) = PartPath::parse(rels_part) else {
                continue;
            };
            let owner_exists = match path.rels_source() {
                Some(RelSource::Package) => true,
                Some(RelSource::Part(owner)) => pkg.has_part(&owner),
                None => false,
            };
            if !owner_exists {
                continue;
            }
            let expected = rels_canonical_hash(&entries, rels_part);
            if let Some(raw) = clean_guard(&guards, &key, expected.as_str()) {
                pkg.write_part(path, raw.into_bytes(), None)?;
                restored_any = true;
            }
        } else if let Some(slide_part) = key.strip_prefix(GUARD_PREFIX_SLIDE) {
            let Ok(path) = PartPath::parse(slide_part) else {
                continue;
            };
            if !pkg.has_part(&path) {
                continue;
            }
            let expected = slide_canonical_hash(&entries, slide_part);
            if let Some(raw) = clean_guard(&guards, &key, expected.as_str()) {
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

/// Read-only in-memory cache of pre-verified blobs for `pptx_engine::collab::assets::export_package`.
struct CachedAssetStore {
    blobs: BTreeMap<BlobRef, Vec<u8>>,
}

impl AssetStore for CachedAssetStore {
    fn put_asset(
        &mut self,
        _bytes: &[u8],
        _content_type: &ContentType,
    ) -> Result<AssetDescriptor, AssetError> {
        Err(AssetError::Storage(
            "CachedAssetStore is read-only during export".to_owned(),
        ))
    }

    fn get_asset(
        &self,
        blob_ref: &BlobRef,
        _expected_sha256: &Sha256Hex,
    ) -> Result<Vec<u8>, AssetError> {
        self.blobs
            .get(blob_ref)
            .cloned()
            .ok_or_else(|| AssetError::NotFound(blob_ref.clone()))
    }
}
