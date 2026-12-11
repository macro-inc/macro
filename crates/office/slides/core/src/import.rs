//! Pure, zero-I/O `.pptx` → [`loro::LoroDoc`] import pipeline.

use std::collections::HashSet;

use loro::{LoroDoc, LoroMap, LoroMovableList, LoroText};
use opc_core::{
    AssetStore, ContentType, OpcError, OpcPackage, PartPath, RawGuard, RelSource, Relationships,
    XmlFragment, extract_binary_part,
};

use crate::error::SlidesError;
use crate::schema::{
    FIELD_BODY_HEAD, FIELD_BODY_OPEN_TAG, FIELD_BODY_TAG, FIELD_CANONICAL_HASH, FIELD_CONTENT_TYPE,
    FIELD_DML_PREFIX, FIELD_ENTRIES, FIELD_MAIN_PART, FIELD_NAME, FIELD_OOXML_ID, FIELD_ORDER_KEY,
    FIELD_PARA_TEMPLATES, FIELD_PARAGRAPHS, FIELD_PART_PATH, FIELD_PRESENTATION_CONTENT_TYPE,
    FIELD_PRESENTATION_ORDER_HASH, FIELD_PRESENTATION_RAW, FIELD_RAW, FIELD_RAW_TX_BODY,
    FIELD_RAW_XML, FIELD_REL_ID, FIELD_SCHEMA_VERSION, FIELD_SHAPE_ID, FIELD_SHAPE_IDS,
    FIELD_SLIDE_ID, META_CONTAINER, OPC_ASSETS_CONTAINER, OPC_PARTS_CONTAINER, OPC_RELS_CONTAINER,
    OPC_TYPES_CONTAINER, SCHEMA_VERSION, SHAPE_TEXTS_CONTAINER, SLIDE_ORDER_CONTAINER,
    SLIDES_CONTAINER, canonical_paragraphs_bytes, canonical_presentation_order_bytes,
    canonical_rels_bytes, canonical_slide_shapes_bytes, loro_err,
};
use crate::types::{SlideOrderKey, is_presentation_content_type};
use crate::xml_ops::{ParsedShapeText, parse_presentation_slides, parse_slide_shapes};

/// Imports a `.pptx` OPC archive into a new [`LoroDoc`], offloading all binary media,
/// embedded fonts, and non-UTF-8 assets through `assets`.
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
    let main_ct = main_ct.expect("checked presentation content type above");

    let doc = LoroDoc::new();

    // 1. Store [Content_Types].xml raw UTF-8 string for lossless passthrough.
    let ct_bytes = package.read_part(&PartPath::content_types())?.into_owned();
    let ct_fragment = XmlFragment::from_utf8(ct_bytes)?;
    let types_map = doc.get_map(OPC_TYPES_CONTAINER);
    types_map
        .insert(FIELD_RAW, ct_fragment.as_str())
        .map_err(loro_err)?;

    // 2. Parse presentation.xml and its slide list (`p:sldIdLst`).
    let pres_bytes = package.read_part(&main_part)?.into_owned();
    let pres_fragment = XmlFragment::from_utf8(pres_bytes)?;
    let pres_slides = parse_presentation_slides(pres_fragment.as_str(), main_part.as_str())?;
    let pres_rels = package.rels_for(&RelSource::Part(main_part.clone()))?;

    let order_pairs: Vec<(u32, opc_core::RelId)> = pres_slides
        .iter()
        .map(|s| (s.ooxml_id, s.rel_id.clone()))
        .collect();
    let pres_guard = RawGuard::new(
        pres_fragment,
        &canonical_presentation_order_bytes(&order_pairs),
    );

    let meta_map = doc.get_map(META_CONTAINER);
    meta_map
        .insert(FIELD_SCHEMA_VERSION, SCHEMA_VERSION)
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_MAIN_PART, main_part.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_PRESENTATION_CONTENT_TYPE, main_ct.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_PRESENTATION_RAW, pres_guard.raw().as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(
            FIELD_PRESENTATION_ORDER_HASH,
            pres_guard.canonical_hash().as_str(),
        )
        .map_err(loro_err)?;

    // 3. Import slides, their slide-level RawGuards, and per-shape LoroText bodies.
    let slide_order = doc.get_movable_list(SLIDE_ORDER_CONTAINER);
    let slides_map = doc.get_map(SLIDES_CONTAINER);
    let shape_texts_map = doc.get_map(SHAPE_TEXTS_CONTAINER);
    let order_keys = SlideOrderKey::keys_between(None, None, pres_slides.len());

    let mut slide_part_keys: HashSet<String> = HashSet::with_capacity(pres_slides.len());

    for (slide_ref, order_key) in pres_slides.iter().zip(order_keys) {
        let resolved = pres_rels.target_part(&slide_ref.rel_id)?.ok_or_else(|| {
            OpcError::MissingPart(format!(
                "slide relationship {} in {}",
                slide_ref.rel_id, main_part
            ))
        })?;
        let slide_path = package
            .canonical_path(&resolved)
            .cloned()
            .unwrap_or(resolved);
        let slide_ct = package
            .content_type_of(&slide_path)
            .ok_or_else(|| OpcError::MissingContentType(slide_path.clone()))?
            .clone();
        let slide_bytes = package.read_part(&slide_path)?.into_owned();
        let slide_fragment = XmlFragment::from_utf8(slide_bytes)?;
        let parsed_shapes = parse_slide_shapes(slide_fragment.as_str(), slide_path.as_str())?;

        let slide_shape_canon_refs: Vec<(&crate::types::ShapeId, &[String])> = parsed_shapes
            .iter()
            .map(|s| (&s.shape_id, s.paragraphs.as_slice()))
            .collect();
        let slide_guard = RawGuard::new(
            slide_fragment,
            &canonical_slide_shapes_bytes(&slide_shape_canon_refs),
        );

        let shape_ids: Vec<&str> = parsed_shapes.iter().map(|s| s.shape_id.as_str()).collect();
        let shape_ids_json = serde_json::to_string(&shape_ids)
            .map_err(|err| SlidesError::CorruptState(err.to_string()))?;

        let slide_entry = slides_map
            .insert_container(slide_ref.slide_id.as_str(), LoroMap::new())
            .map_err(loro_err)?;
        slide_entry
            .insert(FIELD_SLIDE_ID, slide_ref.slide_id.as_str())
            .map_err(loro_err)?;
        slide_entry
            .insert(FIELD_OOXML_ID, i64::from(slide_ref.ooxml_id))
            .map_err(loro_err)?;
        slide_entry
            .insert(FIELD_REL_ID, slide_ref.rel_id.as_str())
            .map_err(loro_err)?;
        slide_entry
            .insert(FIELD_PART_PATH, slide_path.as_str())
            .map_err(loro_err)?;
        slide_entry
            .insert(FIELD_CONTENT_TYPE, slide_ct.as_str())
            .map_err(loro_err)?;
        slide_entry
            .insert(FIELD_ORDER_KEY, order_key.as_str())
            .map_err(loro_err)?;
        slide_entry
            .insert(FIELD_RAW_XML, slide_guard.raw().as_str())
            .map_err(loro_err)?;
        slide_entry
            .insert(FIELD_CANONICAL_HASH, slide_guard.canonical_hash().as_str())
            .map_err(loro_err)?;
        slide_entry
            .insert(FIELD_SHAPE_IDS, shape_ids_json.as_str())
            .map_err(loro_err)?;

        let slide_shapes_map = shape_texts_map
            .insert_container(slide_ref.slide_id.as_str(), LoroMap::new())
            .map_err(loro_err)?;
        for shape in &parsed_shapes {
            write_shape_entry(&slide_shapes_map, shape)?;
        }

        slide_order
            .push(slide_ref.slide_id.as_str())
            .map_err(loro_err)?;
        slide_part_keys.insert(slide_path.opc_key());
    }

    // 4. Import all remaining parts: .rels -> opcRels, UTF-8 XML -> opcParts, binaries -> AssetStore.
    let parts_map = doc.get_map(OPC_PARTS_CONTAINER);
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let main_key = main_part.opc_key();

    for path in package.part_paths() {
        let key = path.opc_key();
        if path.is_content_types() || key == main_key || slide_part_keys.contains(&key) {
            continue;
        }

        if path.is_rels_part() {
            let raw_bytes = package.read_part(path)?.into_owned();
            if let Some(source) = path.rels_source()
                && let Ok(fragment) = XmlFragment::from_utf8(raw_bytes.clone())
            {
                let parsed_rels = Relationships::parse(source, &raw_bytes)?;
                let rel_vec: Vec<opc_core::Relationship> = parsed_rels.iter().cloned().collect();
                let rels_guard = RawGuard::new(fragment, &canonical_rels_bytes(&rel_vec));

                let entry = rels_map
                    .insert_container(path.as_str(), LoroMap::new())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_RAW, rels_guard.raw().as_str())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_CANONICAL_HASH, rels_guard.canonical_hash().as_str())
                    .map_err(loro_err)?;
                let entries_map = entry
                    .insert_container(FIELD_ENTRIES, LoroMap::new())
                    .map_err(loro_err)?;
                for rel in &rel_vec {
                    let json = serde_json::to_string(rel)
                        .map_err(|err| SlidesError::CorruptState(err.to_string()))?;
                    entries_map
                        .insert(rel.id.as_str(), json.as_str())
                        .map_err(loro_err)?;
                }
                continue;
            }
        }

        let ct = package
            .content_type_of(path)
            .ok_or_else(|| OpcError::MissingContentType(path.clone()))?;

        if is_inline_xml_part(path, ct) {
            let raw_bytes = package.read_part(path)?.into_owned();
            if let Ok(fragment) = XmlFragment::from_utf8(raw_bytes) {
                let entry = parts_map
                    .insert_container(path.as_str(), LoroMap::new())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_RAW, fragment.as_str())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_CONTENT_TYPE, ct.as_str())
                    .map_err(loro_err)?;
                continue;
            }
        }

        // Binary media, fonts, OLE embeddings, or non-UTF-8 parts: offload to AssetStore.
        let desc = extract_binary_part(&package, path, assets)?;
        let desc_json = serde_json::to_string(&desc)
            .map_err(|err| SlidesError::CorruptState(err.to_string()))?;
        assets_map
            .insert(path.as_str(), desc_json.as_str())
            .map_err(loro_err)?;
    }

    doc.commit();
    Ok(doc)
}

pub(crate) fn write_shape_entry(
    slide_shapes_map: &LoroMap,
    shape: &ParsedShapeText,
) -> Result<(), SlidesError> {
    let shape_guard = RawGuard::new(
        shape.raw_tx_body.clone(),
        &canonical_paragraphs_bytes(&shape.paragraphs),
    );
    let templates_json = serde_json::to_string(&shape.para_templates)
        .map_err(|err| SlidesError::CorruptState(err.to_string()))?;

    let entry = slide_shapes_map
        .insert_container(shape.shape_id.as_str(), LoroMap::new())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_SHAPE_ID, shape.shape_id.as_str())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_NAME, shape.name.as_str())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_RAW_TX_BODY, shape_guard.raw().as_str())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_CANONICAL_HASH, shape_guard.canonical_hash().as_str())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_BODY_TAG, shape.body_tag.as_str())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_BODY_OPEN_TAG, shape.body_open_tag.as_str())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_BODY_HEAD, shape.body_head.as_str())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_DML_PREFIX, shape.dml_prefix.as_str())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_PARA_TEMPLATES, templates_json.as_str())
        .map_err(loro_err)?;

    let para_list = entry
        .insert_container(FIELD_PARAGRAPHS, LoroMovableList::new())
        .map_err(loro_err)?;
    for (idx, para) in shape.paragraphs.iter().enumerate() {
        let text = para_list
            .insert_container(idx, LoroText::new())
            .map_err(loro_err)?;
        if !para.is_empty() {
            text.insert(0, para).map_err(loro_err)?;
        }
    }
    Ok(())
}

/// Returns `true` for non-media OOXML XML parts stored as UTF-8 text in Loro.
///
/// Media (`image/*`, `audio/*`, `video/*`, `font/*`, `/ppt/media/*`, `/ppt/fonts/*`,
/// `/ppt/embeddings/*`) always return `false` so even SVG images or embedded binaries are
/// offloaded through [`AssetStore`] rather than inlined in Loro.
fn is_inline_xml_part(path: &PartPath, ct: &ContentType) -> bool {
    let lower_path = path.opc_key();
    if lower_path.starts_with("/ppt/media/")
        || lower_path.starts_with("/ppt/fonts/")
        || lower_path.starts_with("/ppt/embeddings/")
    {
        return false;
    }

    let media = ct.media_type().to_ascii_lowercase();
    if media.starts_with("image/")
        || media.starts_with("audio/")
        || media.starts_with("video/")
        || media.starts_with("font/")
        || media.contains("font")
    {
        return false;
    }

    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("xml") || ext.eq_ignore_ascii_case("vml"))
    {
        return true;
    }

    media.ends_with("+xml") || media == "application/xml" || media == "text/xml"
}
