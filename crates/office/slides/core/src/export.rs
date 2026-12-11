//! Pure, zero-I/O [`loro::LoroDoc`] → `.pptx` export pipeline with `RawGuard` passthrough.

use std::collections::{BTreeMap, HashMap, HashSet};

use loro::LoroDoc;
use opc_core::{
    AssetDescriptor, AssetStore, ContentType, IdSource, OpcPackage, PartPath, RawGuard, RelId,
    RelSource, Relationship, RelationshipTarget, Relationships, Sha256Hex, XmlFragment,
    materialize_binary_part,
};

use crate::error::SlidesError;
use crate::schema::{
    FIELD_BODY_HEAD, FIELD_BODY_OPEN_TAG, FIELD_BODY_TAG, FIELD_CANONICAL_HASH, FIELD_CONTENT_TYPE,
    FIELD_DML_PREFIX, FIELD_OOXML_ID, FIELD_PARA_TEMPLATES, FIELD_PARAGRAPHS, FIELD_PART_PATH,
    FIELD_PRESENTATION_CONTENT_TYPE, FIELD_PRESENTATION_ORDER_HASH, FIELD_PRESENTATION_RAW,
    FIELD_RAW, FIELD_RAW_TX_BODY, FIELD_RAW_XML, FIELD_REL_ID, FIELD_SHAPE_IDS, META_CONTAINER,
    OPC_ASSETS_CONTAINER, OPC_PARTS_CONTAINER, OPC_RELS_CONTAINER, OPC_TYPES_CONTAINER,
    SHAPE_TEXTS_CONTAINER, SLIDES_CONTAINER, canonical_paragraphs_bytes,
    canonical_presentation_order_bytes, canonical_rels_bytes, canonical_slide_shapes_bytes,
    derive_id_seed, live_slide_ids, read_i64, read_main_part, read_map, read_movable_list,
    read_opt_map, read_opt_string, read_paragraphs, read_rels_entries, read_string,
};
use crate::types::{MAX_OOXML_SLIDE_ID, MIN_OOXML_SLIDE_ID, ShapeId};
use crate::xml_ops::{
    ParagraphTemplate, parse_slide_shapes, rewrite_presentation_slides, serialize_tx_body,
    splice_tx_bodies,
};

/// Exports a [`LoroDoc`] back into valid `.pptx` archive bytes.
///
/// Untouched slides, untouched shapes on edited slides, untouched `.rels` parts, untouched
/// `presentation.xml`, and untouched `[Content_Types].xml` are emitted byte-identically via
/// [`RawGuard`]. All offloaded binary assets are fetched from `assets` and verified against
/// their recorded SHA-256 digest and byte length.
pub fn export_pptx(doc: &LoroDoc, assets: &dyn AssetStore) -> Result<Vec<u8>, SlidesError> {
    let mut package = OpcPackage::new();

    // 1. Seed [Content_Types].xml first so unmodified parts never mark it dirty.
    let types_map = doc.get_map(OPC_TYPES_CONTAINER);
    let raw_ct = read_string(&types_map, FIELD_RAW)?;
    package.write_part(PartPath::content_types(), raw_ct.into_bytes(), None)?;

    let meta_map = doc.get_map(META_CONTAINER);
    let main_part = read_main_part(doc)?;
    let main_ct = ContentType::parse(&read_string(&meta_map, FIELD_PRESENTATION_CONTENT_TYPE)?)?;
    let pres_raw = read_string(&meta_map, FIELD_PRESENTATION_RAW)?;
    let pres_order_hash =
        Sha256Hex::parse(&read_string(&meta_map, FIELD_PRESENTATION_ORDER_HASH)?)?;

    // 2. Export live slides in CRDT order, using slide-level and shape-level RawGuards,
    // and deterministically resolving any colliding OOXML slide ids after concurrent merges.
    let slides_map = doc.get_map(SLIDES_CONTAINER);
    let shape_texts_map = doc.get_map(SHAPE_TEXTS_CONTAINER);
    let live_ids = live_slide_ids(doc)?;
    let mut live_pres_order: Vec<(u32, RelId)> = Vec::with_capacity(live_ids.len());
    let mut used_ooxml_ids: HashSet<u32> = HashSet::with_capacity(live_ids.len());

    for slide_id in &live_ids {
        let slide_entry = read_map(&slides_map, slide_id.as_str())?;
        let ooxml_id_raw = read_i64(&slide_entry, FIELD_OOXML_ID)?;
        let raw_ooxml_id = u32::try_from(ooxml_id_raw)
            .map_err(|_| SlidesError::CorruptState(format!("invalid ooxml_id {ooxml_id_raw}")))?;
        let ooxml_id = if (MIN_OOXML_SLIDE_ID..=MAX_OOXML_SLIDE_ID).contains(&raw_ooxml_id)
            && !used_ooxml_ids.contains(&raw_ooxml_id)
        {
            raw_ooxml_id
        } else {
            let id_source = IdSource::new(derive_id_seed(0, slide_id.as_str()));
            loop {
                let candidate = id_source
                    .next_in(u64::from(MIN_OOXML_SLIDE_ID)..u64::from(MAX_OOXML_SLIDE_ID))
                    as u32;
                if !used_ooxml_ids.contains(&candidate) {
                    break candidate;
                }
            }
        };
        used_ooxml_ids.insert(ooxml_id);

        let rel_id = RelId::parse(&read_string(&slide_entry, FIELD_REL_ID)?)?;
        let slide_path = PartPath::parse(&read_string(&slide_entry, FIELD_PART_PATH)?)?;
        let slide_ct = ContentType::parse(&read_string(&slide_entry, FIELD_CONTENT_TYPE)?)?;

        let slide_xml_bytes = export_slide_xml(
            &slide_entry,
            read_opt_map(&shape_texts_map, slide_id.as_str()).as_ref(),
            slide_path.as_str(),
        )?;

        let override_ct =
            (package.content_type_of(&slide_path) != Some(&slide_ct)).then_some(slide_ct);
        package.write_part(slide_path, slide_xml_bytes, override_ct)?;
        live_pres_order.push((ooxml_id, rel_id));
    }

    // 3. Export presentation.xml (verbatim if slide list unchanged, surgically rewritten otherwise).
    let pres_guard = RawGuard::from_parts(XmlFragment::new(pres_raw), pres_order_hash);
    let pres_emitted = pres_guard.try_emit(
        &canonical_presentation_order_bytes(&live_pres_order),
        || {
            let rewritten = rewrite_presentation_slides(
                pres_guard.raw().as_str(),
                &live_pres_order,
                main_part.as_str(),
            )?;
            Ok::<XmlFragment, SlidesError>(XmlFragment::new(rewritten))
        },
    )?;
    let main_override = (package.content_type_of(&main_part) != Some(&main_ct)).then_some(main_ct);
    package.write_part(main_part, pres_emitted.into_bytes(), main_override)?;

    // 4. Export non-slide XML parts in deterministic sorted key order.
    let parts_map = doc.get_map(OPC_PARTS_CONTAINER);
    let mut part_keys: Vec<String> = parts_map.keys().map(|k| k.to_string()).collect();
    part_keys.sort();
    for key in part_keys {
        let Some(entry) = read_opt_map(&parts_map, &key) else {
            continue;
        };
        let path = PartPath::parse(&key)?;
        let raw = read_string(&entry, FIELD_RAW)?;
        let ct = ContentType::parse(&read_string(&entry, FIELD_CONTENT_TYPE)?)?;
        let override_ct = (package.content_type_of(&path) != Some(&ct)).then_some(ct);
        package.write_part(path, raw.into_bytes(), override_ct)?;
    }

    // 5. Materialize offloaded binary assets via AssetStore (verifies SHA-256 + byte_len).
    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let mut asset_keys: Vec<String> = assets_map.keys().map(|k| k.to_string()).collect();
    asset_keys.sort();
    for key in asset_keys {
        let path = PartPath::parse(&key)?;
        let desc_json = read_string(&assets_map, &key)?;
        let desc: AssetDescriptor = serde_json::from_str(&desc_json).map_err(|err| {
            SlidesError::CorruptState(format!("invalid asset descriptor for `{key}`: {err}"))
        })?;
        materialize_binary_part(&mut package, path, &desc, assets)?;
    }

    // 6. Export .rels parts (grouped case-insensitively per ECMA-376, verbatim if clean,
    // re-serialized if modified; prune dangling internal targets).
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let mut rels_keys: Vec<String> = rels_map.keys().map(|k| k.to_string()).collect();
    rels_keys.sort();
    let mut rels_groups: BTreeMap<String, Vec<(PartPath, String)>> = BTreeMap::new();
    for key in rels_keys {
        let path = PartPath::parse(&key)?;
        rels_groups
            .entry(path.opc_key())
            .or_default()
            .push((path, key));
    }
    let rels_ct = ContentType::relationships();

    for (_, group) in rels_groups {
        let (rels_path, primary_key) = &group[0];
        let Some(source) = rels_path.rels_source() else {
            return Err(SlidesError::CorruptState(format!(
                "invalid rels path `{primary_key}`"
            )));
        };
        if let RelSource::Part(ref owner) = source
            && !package.has_part(owner)
        {
            continue;
        }

        let mut merged_by_id: BTreeMap<RelId, Relationship> = BTreeMap::new();
        let mut raw_guard_candidate: Option<(String, String)> = None;
        for (_, key) in &group {
            let Some(entry) = read_opt_map(&rels_map, key) else {
                continue;
            };
            if group.len() == 1
                && let (Some(raw), Some(hash_str)) = (
                    read_opt_string(&entry, FIELD_RAW),
                    read_opt_string(&entry, FIELD_CANONICAL_HASH),
                )
            {
                raw_guard_candidate = Some((raw, hash_str));
            }
            for rel in read_rels_entries(&entry)? {
                merged_by_id.insert(rel.id.clone(), rel);
            }
        }

        let live_entries: Vec<Relationship> = merged_by_id
            .into_values()
            .filter(|rel| match &rel.target {
                RelationshipTarget::External(_) => true,
                RelationshipTarget::Internal(target) => source
                    .resolve_target(target)
                    .is_ok_and(|resolved| package.has_part(&resolved)),
            })
            .collect();

        let bytes = match raw_guard_candidate {
            Some((raw, hash_str)) => {
                let guard =
                    RawGuard::from_parts(XmlFragment::new(raw), Sha256Hex::parse(&hash_str)?);
                guard
                    .emit(&canonical_rels_bytes(&live_entries), || {
                        serialize_relationships(source.clone(), &live_entries)
                    })
                    .into_bytes()
            }
            None => serialize_relationships(source, &live_entries).into_bytes(),
        };

        let override_ct =
            (package.content_type_of(rels_path) != Some(&rels_ct)).then_some(rels_ct.clone());
        package.write_part(rels_path.clone(), bytes, override_ct)?;
    }

    // 7. Remove any [Content_Types].xml overrides whose parts were deleted (e.g. DeleteSlide).
    let dangling_overrides: Vec<PartPath> = package
        .content_types()
        .overrides()
        .filter(|(part, _)| !package.has_part(part))
        .map(|(part, _)| part.clone())
        .collect();
    for part in dangling_overrides {
        package.content_types_mut().remove_override(&part);
    }

    Ok(package.save()?)
}

fn serialize_relationships(source: RelSource, entries: &[opc_core::Relationship]) -> XmlFragment {
    let mut rels = Relationships::empty(source);
    for rel in entries {
        let _ = rels.insert(rel.clone());
    }
    XmlFragment::from_utf8(rels.to_bytes()).expect("Relationships::to_bytes is always valid UTF-8")
}

fn export_slide_xml(
    slide_entry: &loro::LoroMap,
    slide_shapes_map: Option<&loro::LoroMap>,
    part_label: &str,
) -> Result<Vec<u8>, SlidesError> {
    let raw_xml = read_string(slide_entry, FIELD_RAW_XML)?;
    let slide_hash = Sha256Hex::parse(&read_string(slide_entry, FIELD_CANONICAL_HASH)?)?;
    let shape_ids_json = read_string(slide_entry, FIELD_SHAPE_IDS)?;
    let shape_id_strs: Vec<String> = serde_json::from_str(&shape_ids_json)
        .map_err(|err| SlidesError::CorruptState(format!("invalid shape_ids JSON: {err}")))?;

    let mut current_shapes: Vec<(ShapeId, Vec<String>)> = Vec::with_capacity(shape_id_strs.len());
    for raw_shape_id in &shape_id_strs {
        let shape_id = ShapeId::parse(raw_shape_id)?;
        let paragraphs = if let Some(shapes_map) = slide_shapes_map
            && let Some(shape_entry) = read_opt_map(shapes_map, shape_id.as_str())
        {
            let para_list = read_movable_list(&shape_entry, FIELD_PARAGRAPHS)?;
            read_paragraphs(&para_list)?
        } else {
            Vec::new()
        };
        current_shapes.push((shape_id, paragraphs));
    }

    let canon_refs: Vec<(&ShapeId, &[String])> = current_shapes
        .iter()
        .map(|(id, paras)| (id, paras.as_slice()))
        .collect();
    let slide_guard = RawGuard::from_parts(XmlFragment::new(raw_xml), slide_hash);

    let emitted = slide_guard.try_emit(&canonical_slide_shapes_bytes(&canon_refs), || {
        let raw = slide_guard.raw().as_str();
        let parsed = parse_slide_shapes(raw, part_label)?;
        let current_by_id: HashMap<&str, &[String]> = current_shapes
            .iter()
            .map(|(id, paras)| (id.as_str(), paras.as_slice()))
            .collect();

        let mut replacements = Vec::new();
        for parsed_shape in &parsed {
            let Some(shapes_map) = slide_shapes_map else {
                continue;
            };
            let Some(shape_entry) = read_opt_map(shapes_map, parsed_shape.shape_id.as_str()) else {
                continue;
            };
            let paragraphs = current_by_id
                .get(parsed_shape.shape_id.as_str())
                .copied()
                .unwrap_or(&[]);

            let raw_tx_body = read_string(&shape_entry, FIELD_RAW_TX_BODY)?;
            let shape_hash = Sha256Hex::parse(&read_string(&shape_entry, FIELD_CANONICAL_HASH)?)?;
            let shape_guard = RawGuard::from_parts(XmlFragment::new(raw_tx_body), shape_hash);
            if !shape_guard.is_dirty(&canonical_paragraphs_bytes(paragraphs)) {
                continue;
            }

            let body_tag = read_string(&shape_entry, FIELD_BODY_TAG)?;
            let body_open_tag = read_string(&shape_entry, FIELD_BODY_OPEN_TAG)?;
            let body_head = read_string(&shape_entry, FIELD_BODY_HEAD)?;
            let dml_prefix = read_string(&shape_entry, FIELD_DML_PREFIX)?;
            let templates_json = read_string(&shape_entry, FIELD_PARA_TEMPLATES)?;
            let templates: Vec<ParagraphTemplate> =
                serde_json::from_str(&templates_json).map_err(|err| {
                    SlidesError::CorruptState(format!("invalid para_templates JSON: {err}"))
                })?;

            let rebuilt = serialize_tx_body(
                &body_tag,
                &body_open_tag,
                &body_head,
                &dml_prefix,
                paragraphs,
                &templates,
            );
            replacements.push((
                parsed_shape.tx_body_span.0,
                parsed_shape.tx_body_span.1,
                rebuilt.as_str().to_owned(),
            ));
        }

        Ok::<XmlFragment, SlidesError>(XmlFragment::new(splice_tx_bodies(raw, &replacements)))
    })?;

    Ok(emitted.into_bytes())
}
