//! Pure, zero-I/O `.pptx` → [`loro::LoroDoc`] import pipeline delegating canonical Format 3
//! decomposition and binary offloading to [`pptx_engine::collab`].

use loro::{LoroDoc, LoroMap};
use opc_core::{
    AssetDescriptor, AssetError, AssetStore, BlobRef, ContentType, OpcError, OpcPackage, PartPath,
    Sha256Hex, XmlFragment,
};

use crate::error::SlidesError;
use crate::schema::{
    FIELD_HASH, FIELD_RAW, GUARD_KEY_MAIN, GUARD_KEY_TYPES, GUARD_PREFIX_RELS, GUARD_PREFIX_SLIDE,
    GUARDS_CONTAINER, loro_err, map_pptx_error, presentation_canonical_hash, rels_canonical_hash,
    slide_canonical_hash, types_canonical_hash,
};
use crate::types::{SLIDE_CONTENT_TYPE, is_presentation_content_type};

/// Imports a `.pptx` OPC archive into a canonical Format 3 [`LoroDoc`], offloading all binary
/// media, embedded fonts, OLE objects, and non-UTF-8 assets through `assets` into `opcAssets`.
pub fn import_pptx(
    package_bytes: &[u8],
    assets: &mut dyn AssetStore,
) -> Result<LoroDoc, SlidesError> {
    let package = OpcPackage::open(package_bytes)?;
    let main_part = package.main_document_part()?;
    let main_ct = package.content_type_of(&main_part).cloned();
    if !main_ct.as_ref().is_some_and(is_presentation_content_type) {
        return Err(SlidesError::NotPresentation {
            part: main_part,
            content_type: main_ct.map(|ct| ct.as_str().to_owned()),
        });
    }

    let mut capturing = CapturingAssetStore {
        inner: assets,
        last_error: None,
    };
    let entries = match pptx_engine::collab::assets::import_package(package_bytes, &mut capturing) {
        Ok(entries) => entries,
        Err(err) => {
            if let Some(asset_err) = capturing.last_error {
                return Err(SlidesError::Opc(OpcError::Asset(asset_err)));
            }
            return Err(map_pptx_error(err));
        }
    };

    let doc = LoroDoc::new();
    pptx_engine::collab::loro::write_entries(&doc, &entries).map_err(map_pptx_error)?;

    // Record optional lossless RawGuards for XML parts that `pptx_engine::collab` decomposes
    // and re-serializes (`[Content_Types].xml`, `.rels`, presentation.xml, slide parts) so
    // no-op round-trips and untouched parts during surgical edits emit byte-identical bytes.
    let guards = doc.get_map(GUARDS_CONTAINER);

    let ct_bytes = package.read_part(&PartPath::content_types())?.into_owned();
    if let Ok(ct_xml) = XmlFragment::from_utf8(ct_bytes) {
        insert_guard(
            &guards,
            GUARD_KEY_TYPES,
            ct_xml.as_str(),
            types_canonical_hash(&entries).as_str(),
        )?;
    }

    let pres_bytes = package.read_part(&main_part)?.into_owned();
    if let Ok(pres_xml) = XmlFragment::from_utf8(pres_bytes) {
        insert_guard(
            &guards,
            GUARD_KEY_MAIN,
            pres_xml.as_str(),
            presentation_canonical_hash(&entries, main_part.as_str()).as_str(),
        )?;
    }

    for path in package.part_paths() {
        if path.is_rels_part() {
            let raw_bytes = package.read_part(path)?.into_owned();
            if let Ok(xml) = XmlFragment::from_utf8(raw_bytes) {
                let guard_key = format!("{GUARD_PREFIX_RELS}{}", path.as_str());
                insert_guard(
                    &guards,
                    &guard_key,
                    xml.as_str(),
                    rels_canonical_hash(&entries, path.as_str()).as_str(),
                )?;
            }
        } else if package
            .content_type_of(path)
            .is_some_and(|ct| ct.media_type().eq_ignore_ascii_case(SLIDE_CONTENT_TYPE))
        {
            let raw_bytes = package.read_part(path)?.into_owned();
            if let Ok(xml) = XmlFragment::from_utf8(raw_bytes) {
                let guard_key = format!("{GUARD_PREFIX_SLIDE}{}", path.as_str());
                insert_guard(
                    &guards,
                    &guard_key,
                    xml.as_str(),
                    slide_canonical_hash(&entries, path.as_str()).as_str(),
                )?;
            }
        }
    }

    doc.commit();
    Ok(doc)
}

fn insert_guard(guards: &LoroMap, key: &str, raw: &str, hash: &str) -> Result<(), SlidesError> {
    let entry = guards
        .insert_container(key, LoroMap::new())
        .map_err(loro_err)?;
    entry.insert(FIELD_RAW, raw).map_err(loro_err)?;
    entry.insert(FIELD_HASH, hash).map_err(loro_err)?;
    Ok(())
}

/// Forwards [`AssetStore`] calls while preserving typed [`AssetError`]s across `pptx_engine`'s
/// stringified error boundary.
struct CapturingAssetStore<'a> {
    inner: &'a mut dyn AssetStore,
    last_error: Option<AssetError>,
}

impl AssetStore for CapturingAssetStore<'_> {
    fn put_asset(
        &mut self,
        bytes: &[u8],
        content_type: &ContentType,
    ) -> Result<AssetDescriptor, AssetError> {
        match self.inner.put_asset(bytes, content_type) {
            Ok(desc) => Ok(desc),
            Err(err) => {
                self.last_error = Some(err.clone());
                Err(err)
            }
        }
    }

    fn get_asset(
        &self,
        blob_ref: &BlobRef,
        expected_sha256: &Sha256Hex,
    ) -> Result<Vec<u8>, AssetError> {
        self.inner.get_asset(blob_ref, expected_sha256)
    }
}
