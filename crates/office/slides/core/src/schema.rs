//! Loro CRDT schema constants, canonical hashing helpers, and typed container accessors.

use std::collections::HashSet;

use loro::{Container, LoroDoc, LoroMap, LoroMovableList, LoroText, LoroValue, ValueOrContainer};
use opc_core::{PartPath, RelId, Relationship, RelationshipTarget, Sha256Hex};

use crate::error::SlidesError;
use crate::types::{ShapeId, SlideId};

/// Schema version written into [`META_CONTAINER`].
pub const SCHEMA_VERSION: i64 = 1;

/// Root `LoroMap` holding presentation-level metadata and presentation XML `RawGuard`.
pub const META_CONTAINER: &str = "slidesMeta";

/// Root `LoroMap` holding untouched non-slide XML parts (`PartPath` -> `{raw, content_type}`).
pub const OPC_PARTS_CONTAINER: &str = "opcParts";

/// Root `LoroMap` holding `[Content_Types].xml` raw XML passthrough data.
pub const OPC_TYPES_CONTAINER: &str = "opcTypes";

/// Root `LoroMap` holding `.rels` parts (`PartPath` -> `{raw, canonical_hash, entries}`).
pub const OPC_RELS_CONTAINER: &str = "opcRels";

/// Root `LoroMap` holding offloaded binary asset descriptors (`PartPath` -> `AssetDescriptor` JSON).
pub const OPC_ASSETS_CONTAINER: &str = "opcAssets";

/// Root `LoroMovableList` holding ordered [`SlideId`] strings.
pub const SLIDE_ORDER_CONTAINER: &str = "slideOrder";

/// Root `LoroMap` holding per-slide metadata and slide-level `RawGuard` (`SlideId` -> `LoroMap`).
pub const SLIDES_CONTAINER: &str = "slides";

/// Root `LoroMap` holding per-slide shape text bodies (`SlideId` -> `LoroMap(ShapeId -> LoroMap)`).
pub const SHAPE_TEXTS_CONTAINER: &str = "shapeTexts";

// Field names inside `slidesMeta`.
pub(crate) const FIELD_SCHEMA_VERSION: &str = "schema_version";
pub(crate) const FIELD_MAIN_PART: &str = "main_part";
pub(crate) const FIELD_PRESENTATION_RAW: &str = "presentation_raw";
pub(crate) const FIELD_PRESENTATION_ORDER_HASH: &str = "presentation_order_hash";
pub(crate) const FIELD_PRESENTATION_CONTENT_TYPE: &str = "presentation_content_type";

// Shared field names across maps.
pub(crate) const FIELD_RAW: &str = "raw";
pub(crate) const FIELD_CONTENT_TYPE: &str = "content_type";
pub(crate) const FIELD_CANONICAL_HASH: &str = "canonical_hash";
pub(crate) const FIELD_ENTRIES: &str = "entries";

// Field names inside per-slide maps (`slides[slide_id]`).
pub(crate) const FIELD_SLIDE_ID: &str = "slide_id";
pub(crate) const FIELD_OOXML_ID: &str = "ooxml_id";
pub(crate) const FIELD_REL_ID: &str = "rel_id";
pub(crate) const FIELD_PART_PATH: &str = "part_path";
pub(crate) const FIELD_ORDER_KEY: &str = "order_key";
pub(crate) const FIELD_RAW_XML: &str = "raw_xml";
pub(crate) const FIELD_SHAPE_IDS: &str = "shape_ids";

// Field names inside per-shape maps (`shapeTexts[slide_id][shape_id]`).
pub(crate) const FIELD_SHAPE_ID: &str = "shape_id";
pub(crate) const FIELD_NAME: &str = "name";
pub(crate) const FIELD_RAW_TX_BODY: &str = "raw_tx_body";
pub(crate) const FIELD_BODY_TAG: &str = "body_tag";
pub(crate) const FIELD_BODY_OPEN_TAG: &str = "body_open_tag";
pub(crate) const FIELD_BODY_HEAD: &str = "body_head";
pub(crate) const FIELD_DML_PREFIX: &str = "dml_prefix";
pub(crate) const FIELD_PARA_TEMPLATES: &str = "para_templates";
pub(crate) const FIELD_PARAGRAPHS: &str = "paragraphs";

/// Maps a Loro error into [`SlidesError::Loro`].
pub(crate) fn loro_err(err: impl std::fmt::Display) -> SlidesError {
    SlidesError::Loro(err.to_string())
}

/// Inserts a length-prefixed UTF-8 slice into `buf` for collision-free canonical hashing.
fn push_len_prefixed(buf: &mut Vec<u8>, s: &str) {
    let len = s.len() as u64;
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
}

/// Computes canonical model bytes for a shape's paragraph text list.
pub(crate) fn canonical_paragraphs_bytes(paragraphs: &[String]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&(paragraphs.len() as u64).to_le_bytes());
    for para in paragraphs {
        push_len_prefixed(&mut buf, para);
    }
    buf
}

/// Computes canonical model bytes for all shape text bodies on a slide.
pub(crate) fn canonical_slide_shapes_bytes(shapes: &[(&ShapeId, &[String])]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&(shapes.len() as u64).to_le_bytes());
    for (shape_id, paragraphs) in shapes {
        push_len_prefixed(&mut buf, shape_id.as_str());
        let para_bytes = canonical_paragraphs_bytes(paragraphs);
        buf.extend_from_slice(&(para_bytes.len() as u64).to_le_bytes());
        buf.extend_from_slice(&para_bytes);
    }
    buf
}

/// Computes canonical model bytes for `presentation.xml`'s ordered `(ooxml_id, rel_id)` list.
pub(crate) fn canonical_presentation_order_bytes(slides: &[(u32, RelId)]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&(slides.len() as u64).to_le_bytes());
    for (ooxml_id, rel_id) in slides {
        buf.extend_from_slice(&ooxml_id.to_le_bytes());
        push_len_prefixed(&mut buf, rel_id.as_str());
    }
    buf
}

/// Computes canonical model bytes for a `.rels` part (sorted deterministically by [`RelId`]).
pub(crate) fn canonical_rels_bytes(rels: &[Relationship]) -> Vec<u8> {
    let mut sorted: Vec<&Relationship> = rels.iter().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));

    let mut buf = Vec::new();
    buf.extend_from_slice(&(sorted.len() as u64).to_le_bytes());
    for rel in sorted {
        push_len_prefixed(&mut buf, rel.id.as_str());
        push_len_prefixed(&mut buf, rel.rel_type.as_str());
        match &rel.target {
            RelationshipTarget::Internal(t) => {
                buf.push(0);
                push_len_prefixed(&mut buf, t);
            }
            RelationshipTarget::External(t) => {
                buf.push(1);
                push_len_prefixed(&mut buf, t);
            }
        }
    }
    buf
}

/// Reads a required UTF-8 string field from `map`.
pub(crate) fn read_string(map: &LoroMap, key: &str) -> Result<String, SlidesError> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => Ok(s.to_string()),
        _ => Err(SlidesError::CorruptState(format!(
            "missing string field `{key}`"
        ))),
    }
}

/// Reads an optional UTF-8 string field from `map`.
pub(crate) fn read_opt_string(map: &LoroMap, key: &str) -> Option<String> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => Some(s.to_string()),
        _ => None,
    }
}

/// Reads a required `i64` field from `map`.
pub(crate) fn read_i64(map: &LoroMap, key: &str) -> Result<i64, SlidesError> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::I64(n))) => Ok(n),
        _ => Err(SlidesError::CorruptState(format!(
            "missing i64 field `{key}`"
        ))),
    }
}

/// Reads a required nested [`LoroMap`] from `map`.
pub(crate) fn read_map(map: &LoroMap, key: &str) -> Result<LoroMap, SlidesError> {
    match map.get(key) {
        Some(ValueOrContainer::Container(Container::Map(child))) => Ok(child),
        _ => Err(SlidesError::CorruptState(format!(
            "missing map container `{key}`"
        ))),
    }
}

/// Reads an optional nested [`LoroMap`] from `map`.
pub(crate) fn read_opt_map(map: &LoroMap, key: &str) -> Option<LoroMap> {
    match map.get(key) {
        Some(ValueOrContainer::Container(Container::Map(child))) => Some(child),
        _ => None,
    }
}

/// Finds the stored key in `map` matching `target` under case-insensitive OPC part-name rules.
pub(crate) fn find_opc_map_key(map: &LoroMap, target: &PartPath) -> Option<String> {
    let mut keys: Vec<String> = map.keys().map(|k| k.to_string()).collect();
    keys.sort();
    keys.into_iter()
        .find(|k| PartPath::parse(k).is_ok_and(|p| p.eq_opc(target)))
}

/// Reads a required nested [`LoroMovableList`] from `map`.
pub(crate) fn read_movable_list(map: &LoroMap, key: &str) -> Result<LoroMovableList, SlidesError> {
    match map.get(key) {
        Some(ValueOrContainer::Container(Container::MovableList(list))) => Ok(list),
        _ => Err(SlidesError::CorruptState(format!(
            "missing movable list container `{key}`"
        ))),
    }
}

/// Reads all paragraph strings from a shape's `paragraphs` [`LoroMovableList`] of [`LoroText`]s.
pub(crate) fn read_paragraphs(list: &LoroMovableList) -> Result<Vec<String>, SlidesError> {
    let mut out = Vec::with_capacity(list.len());
    for idx in 0..list.len() {
        match list.get(idx) {
            Some(ValueOrContainer::Container(Container::Text(text))) => {
                out.push(text.to_string());
            }
            _ => {
                return Err(SlidesError::CorruptState(format!(
                    "expected LoroText at paragraph index {idx}"
                )));
            }
        }
    }
    Ok(out)
}

/// Returns the [`LoroText`] container at `index` in a shape's `paragraphs` list.
pub(crate) fn get_paragraph_text(
    list: &LoroMovableList,
    index: usize,
) -> Result<Option<LoroText>, SlidesError> {
    if index >= list.len() {
        return Ok(None);
    }
    match list.get(index) {
        Some(ValueOrContainer::Container(Container::Text(text))) => Ok(Some(text)),
        _ => Err(SlidesError::CorruptState(format!(
            "expected LoroText at paragraph index {index}"
        ))),
    }
}

/// Returns the ordered list of live [`SlideId`]s (present in both `slideOrder` and `slides` map),
/// deduplicated deterministically so concurrent deletes or reorders never resurrect removed slides.
pub(crate) fn live_slide_ids(doc: &LoroDoc) -> Result<Vec<SlideId>, SlidesError> {
    let order = doc.get_movable_list(SLIDE_ORDER_CONTAINER);
    let slides_map = doc.get_map(SLIDES_CONTAINER);
    let mut seen = HashSet::new();
    let mut result = Vec::with_capacity(order.len());

    for idx in 0..order.len() {
        let Some(ValueOrContainer::Value(LoroValue::String(raw_id))) = order.get(idx) else {
            continue;
        };
        let id_str = raw_id.to_string();
        if read_opt_map(&slides_map, &id_str).is_none() {
            continue;
        }
        if seen.insert(id_str.clone()) {
            result.push(SlideId::parse(&id_str)?);
        }
    }
    Ok(result)
}

/// Reads the presentation main part [`PartPath`] from [`META_CONTAINER`].
pub(crate) fn read_main_part(doc: &LoroDoc) -> Result<PartPath, SlidesError> {
    let meta = doc.get_map(META_CONTAINER);
    let raw = read_string(&meta, FIELD_MAIN_PART)?;
    Ok(PartPath::parse(&raw)?)
}

/// Reads all [`Relationship`] entries from an `opcRels` entry map, sorted by [`RelId`].
pub(crate) fn read_rels_entries(rels_entry: &LoroMap) -> Result<Vec<Relationship>, SlidesError> {
    let entries_map = read_map(rels_entry, FIELD_ENTRIES)?;
    let mut keys: Vec<String> = entries_map.keys().map(|k| k.to_string()).collect();
    keys.sort();

    let mut rels = Vec::with_capacity(keys.len());
    for key in keys {
        let json = read_string(&entries_map, &key)?;
        let rel: Relationship = serde_json::from_str(&json).map_err(|err| {
            SlidesError::CorruptState(format!("invalid relationship JSON for `{key}`: {err}"))
        })?;
        rels.push(rel);
    }
    Ok(rels)
}

/// Computes a deterministic 64-bit seed from `peer_id` and `label` for collision-free [`opc_core::IdSource`].
pub(crate) fn derive_id_seed(peer_id: u64, label: &str) -> u64 {
    let mut input = Vec::with_capacity(8 + label.len());
    input.extend_from_slice(&peer_id.to_le_bytes());
    input.extend_from_slice(label.as_bytes());
    let digest = Sha256Hex::digest(&input);
    let first_16 = &digest.as_str()[..16];
    u64::from_str_radix(first_16, 16).expect("16 hex digits always parse as u64")
}
