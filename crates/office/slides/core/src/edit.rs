//! Typed PresentationML edit operations applied atomically to [`loro::LoroDoc`].

use std::collections::HashSet;

use loro::{LoroDoc, LoroMap, LoroMovableList, LoroText, LoroValue, ValueOrContainer};
use opc_core::{
    AssetDescriptor, AssetStore, ContentType, EditSummary, IdSource, PartPath, RelId, RelSource,
    RelType, Relationship, RelationshipTarget,
};
use serde::{Deserialize, Serialize};

use crate::error::SlidesError;
use crate::schema::{
    FIELD_BODY_HEAD, FIELD_BODY_OPEN_TAG, FIELD_BODY_TAG, FIELD_CANONICAL_HASH, FIELD_CONTENT_TYPE,
    FIELD_DML_PREFIX, FIELD_ENTRIES, FIELD_NAME, FIELD_OOXML_ID, FIELD_ORDER_KEY,
    FIELD_PARA_TEMPLATES, FIELD_PARAGRAPHS, FIELD_PART_PATH, FIELD_RAW_TX_BODY, FIELD_RAW_XML,
    FIELD_REL_ID, FIELD_SHAPE_ID, FIELD_SHAPE_IDS, FIELD_SLIDE_ID, OPC_ASSETS_CONTAINER,
    OPC_PARTS_CONTAINER, OPC_RELS_CONTAINER, SHAPE_TEXTS_CONTAINER, SLIDE_ORDER_CONTAINER,
    SLIDES_CONTAINER, derive_id_seed, find_opc_map_key, get_paragraph_text, live_slide_ids,
    loro_err, read_i64, read_main_part, read_map, read_movable_list, read_opt_map, read_paragraphs,
    read_rels_entries, read_string,
};
use crate::types::{
    MAX_OOXML_SLIDE_ID, MIN_OOXML_SLIDE_ID, SLIDE_REL_TYPE, ShapeId, SlideId, SlideOrderKey,
};

const NOTES_SLIDE_REL_SUFFIX: &str = "/relationships/notesSlide";
const COMMENTS_REL_SUFFIX: &str = "/relationships/comments";

/// Typed, CRDT-safe edit operations supported by [`crate::SlidesEngine`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlideEditOp {
    /// Replaces all paragraphs inside a single shape's text body.
    ReplaceShapeText {
        /// Target slide identifier.
        slide_id: SlideId,
        /// Target shape identifier on that slide.
        shape_id: ShapeId,
        /// Replacement paragraph texts (one string per `<a:p>`).
        paragraphs: Vec<String>,
    },
    /// Inserts `text` at a Unicode scalar offset inside a shape paragraph's [`LoroText`].
    ///
    /// Concurrent `InsertText` operations from multiple peers on the same shape paragraph
    /// merge character-by-character without losing keystrokes.
    InsertText {
        /// Target slide identifier.
        slide_id: SlideId,
        /// Target shape identifier on that slide.
        shape_id: ShapeId,
        /// Zero-based paragraph index inside the shape text body.
        paragraph_index: usize,
        /// Zero-based Unicode scalar offset within the paragraph.
        char_offset: usize,
        /// UTF-8 text to insert.
        text: String,
    },
    /// Deletes `len` Unicode scalar characters starting at `char_offset` in a shape paragraph.
    DeleteText {
        /// Target slide identifier.
        slide_id: SlideId,
        /// Target shape identifier on that slide.
        shape_id: ShapeId,
        /// Zero-based paragraph index inside the shape text body.
        paragraph_index: usize,
        /// Zero-based Unicode scalar start offset within the paragraph.
        char_offset: usize,
        /// Number of Unicode scalar characters to delete.
        len: usize,
    },
    /// Duplicates an existing slide (including its shapes and non-notes relationships) under
    /// `new_slide_id`, allocating a collision-resistant part path, `RelId`, and OOXML slide id.
    DuplicateSlide {
        /// Existing slide to clone.
        source_slide_id: SlideId,
        /// Fresh unique identifier for the duplicated slide.
        new_slide_id: SlideId,
        /// Optional insertion index in the live slide list (defaults to immediately after source).
        insert_at: Option<usize>,
    },
    /// Deletes a slide and cleans up its presentation entry, relationships, and `[Content_Types]`.
    DeleteSlide {
        /// Slide to remove.
        slide_id: SlideId,
    },
    /// Moves a slide to a new zero-based position in the live slide order.
    ReorderSlide {
        /// Slide to move.
        slide_id: SlideId,
        /// Destination zero-based index among live slides.
        to_index: usize,
    },
    /// Replaces an existing offloaded binary media/font part through [`AssetStore`].
    ReplaceMediaAsset {
        /// Canonical OPC path of the binary part (for example `/ppt/media/image1.png`).
        part_path: PartPath,
        /// New raw binary payload bytes.
        bytes: Vec<u8>,
        /// Content type of the replacement payload.
        content_type: ContentType,
    },
}

/// Applies a single [`SlideEditOp`] to `doc`, commits the Loro transaction, and returns an
/// [`EditSummary`] naming every OPC part affected.
pub fn apply_slide_edit(
    doc: &LoroDoc,
    op: &SlideEditOp,
    assets: &mut dyn AssetStore,
) -> Result<EditSummary, SlidesError> {
    let touched = match op {
        SlideEditOp::ReplaceShapeText {
            slide_id,
            shape_id,
            paragraphs,
        } => apply_replace_shape_text(doc, slide_id, shape_id, paragraphs)?,
        SlideEditOp::InsertText {
            slide_id,
            shape_id,
            paragraph_index,
            char_offset,
            text,
        } => apply_insert_text(
            doc,
            slide_id,
            shape_id,
            *paragraph_index,
            *char_offset,
            text,
        )?,
        SlideEditOp::DeleteText {
            slide_id,
            shape_id,
            paragraph_index,
            char_offset,
            len,
        } => apply_delete_text(
            doc,
            slide_id,
            shape_id,
            *paragraph_index,
            *char_offset,
            *len,
        )?,
        SlideEditOp::DuplicateSlide {
            source_slide_id,
            new_slide_id,
            insert_at,
        } => apply_duplicate_slide(doc, source_slide_id, new_slide_id, *insert_at)?,
        SlideEditOp::DeleteSlide { slide_id } => apply_delete_slide(doc, slide_id)?,
        SlideEditOp::ReorderSlide { slide_id, to_index } => {
            apply_reorder_slide(doc, slide_id, *to_index)?
        }
        SlideEditOp::ReplaceMediaAsset {
            part_path,
            bytes,
            content_type,
        } => apply_replace_media_asset(doc, part_path, bytes, content_type, assets)?,
    };

    doc.commit();
    Ok(EditSummary {
        touched_parts: touched,
        version: format!("{:?}", doc.oplog_vv()),
    })
}

fn lookup_slide_and_shape_paragraphs(
    doc: &LoroDoc,
    slide_id: &SlideId,
    shape_id: &ShapeId,
) -> Result<(PartPath, LoroMovableList), SlidesError> {
    let slides_map = doc.get_map(SLIDES_CONTAINER);
    let slide_entry = read_opt_map(&slides_map, slide_id.as_str())
        .ok_or_else(|| SlidesError::SlideNotFound(slide_id.clone()))?;
    let slide_path = PartPath::parse(&read_string(&slide_entry, FIELD_PART_PATH)?)?;

    let shape_texts_map = doc.get_map(SHAPE_TEXTS_CONTAINER);
    let slide_shapes = read_opt_map(&shape_texts_map, slide_id.as_str()).ok_or_else(|| {
        SlidesError::ShapeNotFound {
            slide_id: slide_id.clone(),
            shape_id: shape_id.clone(),
        }
    })?;
    let shape_entry = read_opt_map(&slide_shapes, shape_id.as_str()).ok_or_else(|| {
        SlidesError::ShapeNotFound {
            slide_id: slide_id.clone(),
            shape_id: shape_id.clone(),
        }
    })?;
    let para_list = read_movable_list(&shape_entry, FIELD_PARAGRAPHS)?;
    Ok((slide_path, para_list))
}

fn apply_replace_shape_text(
    doc: &LoroDoc,
    slide_id: &SlideId,
    shape_id: &ShapeId,
    paragraphs: &[String],
) -> Result<Vec<PartPath>, SlidesError> {
    let (slide_path, para_list) = lookup_slide_and_shape_paragraphs(doc, slide_id, shape_id)?;
    let existing_len = para_list.len();
    let shared_len = existing_len.min(paragraphs.len());

    for (idx, new_para) in paragraphs.iter().enumerate().take(shared_len) {
        let Some(text) = get_paragraph_text(&para_list, idx)? else {
            return Err(SlidesError::CorruptState(format!(
                "missing paragraph container at index {idx}"
            )));
        };
        let old_len = text.len_unicode();
        if old_len > 0 {
            text.delete(0, old_len).map_err(loro_err)?;
        }
        if !new_para.is_empty() {
            text.insert(0, new_para).map_err(loro_err)?;
        }
    }

    if paragraphs.len() > existing_len {
        for (idx, new_para) in paragraphs.iter().enumerate().skip(existing_len) {
            let text = para_list
                .insert_container(idx, LoroText::new())
                .map_err(loro_err)?;
            if !new_para.is_empty() {
                text.insert(0, new_para).map_err(loro_err)?;
            }
        }
    } else if existing_len > paragraphs.len() {
        para_list
            .delete(paragraphs.len(), existing_len - paragraphs.len())
            .map_err(loro_err)?;
    }

    Ok(vec![slide_path])
}

fn apply_insert_text(
    doc: &LoroDoc,
    slide_id: &SlideId,
    shape_id: &ShapeId,
    paragraph_index: usize,
    char_offset: usize,
    text_to_insert: &str,
) -> Result<Vec<PartPath>, SlidesError> {
    let (slide_path, para_list) = lookup_slide_and_shape_paragraphs(doc, slide_id, shape_id)?;
    let count = para_list.len();
    let Some(text) = get_paragraph_text(&para_list, paragraph_index)? else {
        return Err(SlidesError::ParagraphOutOfBounds {
            slide_id: slide_id.clone(),
            shape_id: shape_id.clone(),
            paragraph_index,
            paragraph_count: count,
        });
    };

    let current_len = text.len_unicode();
    if char_offset > current_len {
        return Err(SlidesError::CharOffsetOutOfBounds {
            offset: char_offset,
            end: char_offset,
            len: current_len,
        });
    }
    text.insert(char_offset, text_to_insert).map_err(loro_err)?;
    Ok(vec![slide_path])
}

fn apply_delete_text(
    doc: &LoroDoc,
    slide_id: &SlideId,
    shape_id: &ShapeId,
    paragraph_index: usize,
    char_offset: usize,
    len: usize,
) -> Result<Vec<PartPath>, SlidesError> {
    let (slide_path, para_list) = lookup_slide_and_shape_paragraphs(doc, slide_id, shape_id)?;
    let count = para_list.len();
    let Some(text) = get_paragraph_text(&para_list, paragraph_index)? else {
        return Err(SlidesError::ParagraphOutOfBounds {
            slide_id: slide_id.clone(),
            shape_id: shape_id.clone(),
            paragraph_index,
            paragraph_count: count,
        });
    };

    let current_len = text.len_unicode();
    let end = char_offset
        .checked_add(len)
        .ok_or(SlidesError::CharOffsetOutOfBounds {
            offset: char_offset,
            end: usize::MAX,
            len: current_len,
        })?;
    if end > current_len {
        return Err(SlidesError::CharOffsetOutOfBounds {
            offset: char_offset,
            end,
            len: current_len,
        });
    }
    if len > 0 {
        text.delete(char_offset, len).map_err(loro_err)?;
    }
    Ok(vec![slide_path])
}

fn apply_duplicate_slide(
    doc: &LoroDoc,
    source_slide_id: &SlideId,
    new_slide_id: &SlideId,
    insert_at: Option<usize>,
) -> Result<Vec<PartPath>, SlidesError> {
    let slides_map = doc.get_map(SLIDES_CONTAINER);
    if read_opt_map(&slides_map, new_slide_id.as_str()).is_some() {
        return Err(SlidesError::DuplicateSlideId(new_slide_id.clone()));
    }
    let source_entry = read_opt_map(&slides_map, source_slide_id.as_str())
        .ok_or_else(|| SlidesError::SlideNotFound(source_slide_id.clone()))?;

    let main_part = read_main_part(doc)?;
    let pres_rels_path = main_part.rels_part_path();
    let source_path = PartPath::parse(&read_string(&source_entry, FIELD_PART_PATH)?)?;
    let source_ct = read_string(&source_entry, FIELD_CONTENT_TYPE)?;
    let source_raw_xml = read_string(&source_entry, FIELD_RAW_XML)?;
    let source_canon_hash = read_string(&source_entry, FIELD_CANONICAL_HASH)?;
    let source_shape_ids_json = read_string(&source_entry, FIELD_SHAPE_IDS)?;
    let shape_ids: Vec<String> = serde_json::from_str(&source_shape_ids_json)
        .map_err(|err| SlidesError::CorruptState(err.to_string()))?;

    // Collect existing OOXML slide ids, part paths, and presentation rel ids for collision checks.
    let mut used_ooxml_ids: HashSet<u32> = HashSet::new();
    let mut used_part_keys: HashSet<String> = HashSet::new();
    for key in slides_map.keys() {
        if let Some(entry) = read_opt_map(&slides_map, &key) {
            if let Ok(n) = read_i64(&entry, FIELD_OOXML_ID)
                && let Ok(u) = u32::try_from(n)
            {
                used_ooxml_ids.insert(u);
            }
            if let Ok(p) = read_string(&entry, FIELD_PART_PATH)
                && let Ok(pp) = PartPath::parse(&p)
            {
                used_part_keys.insert(pp.opc_key());
            }
        }
    }
    let parts_map = doc.get_map(OPC_PARTS_CONTAINER);
    for key in parts_map.keys() {
        if let Ok(pp) = PartPath::parse(&key) {
            used_part_keys.insert(pp.opc_key());
        }
    }

    let id_source = IdSource::new(derive_id_seed(0, new_slide_id.as_str()));

    let new_ooxml_id = match new_slide_id.ooxml_numeric_id() {
        Some(n) if !used_ooxml_ids.contains(&n) => n,
        _ => loop {
            let candidate = id_source
                .next_in(u64::from(MIN_OOXML_SLIDE_ID)..u64::from(MAX_OOXML_SLIDE_ID))
                as u32;
            if !used_ooxml_ids.contains(&candidate) {
                break candidate;
            }
        },
    };

    let slide_dir = source_path.dir();
    let new_part_path = loop {
        let suffix = id_source.next_in(10_000..1_000_000_000);
        let candidate = PartPath::parse(&format!("{slide_dir}/slide_{suffix}.xml"))?;
        if !used_part_keys.contains(&candidate.opc_key()) {
            break candidate;
        }
    };

    // Allocate a unique RelId in presentation.xml.rels (case-insensitive lookup) and register the slide relationship.
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let (actual_pres_rels_path, pres_rels_entry) =
        match find_opc_map_key(&rels_map, &pres_rels_path)
            .and_then(|key| read_opt_map(&rels_map, &key).map(|entry| (key, entry)))
        {
            Some((key, existing)) => (PartPath::parse(&key)?, existing),
            None => {
                let created = rels_map
                    .insert_container(pres_rels_path.as_str(), LoroMap::new())
                    .map_err(loro_err)?;
                created
                    .insert_container(FIELD_ENTRIES, LoroMap::new())
                    .map_err(loro_err)?;
                (pres_rels_path, created)
            }
        };
    let pres_rels_entries = read_map(&pres_rels_entry, FIELD_ENTRIES)?;
    let new_rel_id: RelId = loop {
        let candidate = id_source.next_rel_id();
        if pres_rels_entries.get(candidate.as_str()).is_none() {
            break candidate;
        }
    };
    let rel_target = RelSource::Part(main_part.clone()).relative_target(&new_part_path);
    let new_pres_rel = Relationship {
        id: new_rel_id.clone(),
        rel_type: RelType::parse(SLIDE_REL_TYPE)?,
        target: RelationshipTarget::Internal(rel_target),
    };
    let pres_rel_json = serde_json::to_string(&new_pres_rel)
        .map_err(|err| SlidesError::CorruptState(err.to_string()))?;
    pres_rels_entries
        .insert(new_rel_id.as_str(), pres_rel_json.as_str())
        .map_err(loro_err)?;

    // Determine target position in slideOrder and compute a SlideOrderKey between neighbors.
    let live_ids = live_slide_ids(doc)?;
    let source_live_idx = live_ids
        .iter()
        .position(|id| id == source_slide_id)
        .unwrap_or(live_ids.len().saturating_sub(1));
    let target_live_idx = insert_at.unwrap_or(source_live_idx + 1).min(live_ids.len());

    let prev_key = target_live_idx
        .checked_sub(1)
        .and_then(|i| live_ids.get(i))
        .and_then(|id| read_slide_order_key(&slides_map, id));
    let next_key = live_ids
        .get(target_live_idx)
        .and_then(|id| read_slide_order_key(&slides_map, id));
    let new_order_key = SlideOrderKey::between(prev_key.as_ref(), next_key.as_ref());

    // Create the new slide entry in `slides`.
    let new_slide_entry = slides_map
        .insert_container(new_slide_id.as_str(), LoroMap::new())
        .map_err(loro_err)?;
    new_slide_entry
        .insert(FIELD_SLIDE_ID, new_slide_id.as_str())
        .map_err(loro_err)?;
    new_slide_entry
        .insert(FIELD_OOXML_ID, i64::from(new_ooxml_id))
        .map_err(loro_err)?;
    new_slide_entry
        .insert(FIELD_REL_ID, new_rel_id.as_str())
        .map_err(loro_err)?;
    new_slide_entry
        .insert(FIELD_PART_PATH, new_part_path.as_str())
        .map_err(loro_err)?;
    new_slide_entry
        .insert(FIELD_CONTENT_TYPE, source_ct.as_str())
        .map_err(loro_err)?;
    new_slide_entry
        .insert(FIELD_ORDER_KEY, new_order_key.as_str())
        .map_err(loro_err)?;
    new_slide_entry
        .insert(FIELD_RAW_XML, source_raw_xml.as_str())
        .map_err(loro_err)?;
    new_slide_entry
        .insert(FIELD_CANONICAL_HASH, source_canon_hash.as_str())
        .map_err(loro_err)?;
    new_slide_entry
        .insert(FIELD_SHAPE_IDS, source_shape_ids_json.as_str())
        .map_err(loro_err)?;

    // Copy all shape text bodies (preserving current edited paragraphs and formatting templates).
    let shape_texts_map = doc.get_map(SHAPE_TEXTS_CONTAINER);
    let new_shapes_map = shape_texts_map
        .insert_container(new_slide_id.as_str(), LoroMap::new())
        .map_err(loro_err)?;
    if let Some(source_shapes_map) = read_opt_map(&shape_texts_map, source_slide_id.as_str()) {
        for shape_id_str in &shape_ids {
            let Some(src_shape) = read_opt_map(&source_shapes_map, shape_id_str) else {
                continue;
            };
            copy_shape_entry(&src_shape, &new_shapes_map, shape_id_str)?;
        }
    }

    // Copy the source slide's .rels (excluding 1:1 notesSlide and comments relationships).
    let mut touched = vec![main_part, actual_pres_rels_path, new_part_path.clone()];
    let source_rels_path = source_path.rels_part_path();
    if let Some(source_rels_key) = find_opc_map_key(&rels_map, &source_rels_path)
        && let Some(source_rels_entry) = read_opt_map(&rels_map, &source_rels_key)
    {
        let source_rels = read_rels_entries(&source_rels_entry)?;
        let source_owner = RelSource::Part(source_path);
        let new_owner = RelSource::Part(new_part_path.clone());
        let new_rels_path = new_part_path.rels_part_path();

        let copied_rels: Vec<Relationship> = source_rels
            .into_iter()
            .filter(|r| {
                !r.rel_type.as_str().ends_with(NOTES_SLIDE_REL_SUFFIX)
                    && !r.rel_type.as_str().ends_with(COMMENTS_REL_SUFFIX)
            })
            .map(|mut r| {
                if let RelationshipTarget::Internal(ref raw_target) = r.target
                    && let Ok(resolved) = source_owner.resolve_target(raw_target)
                {
                    r.target = RelationshipTarget::Internal(new_owner.relative_target(&resolved));
                }
                r
            })
            .collect();

        if !copied_rels.is_empty() {
            let new_rels_entry = rels_map
                .insert_container(new_rels_path.as_str(), LoroMap::new())
                .map_err(loro_err)?;
            let new_entries_map = new_rels_entry
                .insert_container(FIELD_ENTRIES, LoroMap::new())
                .map_err(loro_err)?;
            for rel in &copied_rels {
                let json = serde_json::to_string(rel)
                    .map_err(|err| SlidesError::CorruptState(err.to_string()))?;
                new_entries_map
                    .insert(rel.id.as_str(), json.as_str())
                    .map_err(loro_err)?;
            }
            touched.push(new_rels_path);
        }
    }

    // Insert new_slide_id into `slideOrder` at the matching raw index.
    let slide_order = doc.get_movable_list(SLIDE_ORDER_CONTAINER);
    let raw_insert_idx = raw_insert_index_for_live_pos(&slide_order, &live_ids, target_live_idx);
    slide_order
        .insert(raw_insert_idx, new_slide_id.as_str())
        .map_err(loro_err)?;

    touched.push(PartPath::content_types());
    Ok(touched)
}

fn copy_shape_entry(
    src_shape: &LoroMap,
    dst_shapes_map: &LoroMap,
    shape_id_str: &str,
) -> Result<(), SlidesError> {
    let dst = dst_shapes_map
        .insert_container(shape_id_str, LoroMap::new())
        .map_err(loro_err)?;
    for field in [
        FIELD_SHAPE_ID,
        FIELD_NAME,
        FIELD_RAW_TX_BODY,
        FIELD_CANONICAL_HASH,
        FIELD_BODY_TAG,
        FIELD_BODY_OPEN_TAG,
        FIELD_BODY_HEAD,
        FIELD_DML_PREFIX,
        FIELD_PARA_TEMPLATES,
    ] {
        let val = read_string(src_shape, field)?;
        dst.insert(field, val.as_str()).map_err(loro_err)?;
    }

    let src_paras = read_paragraphs(&read_movable_list(src_shape, FIELD_PARAGRAPHS)?)?;
    let dst_paras = dst
        .insert_container(FIELD_PARAGRAPHS, LoroMovableList::new())
        .map_err(loro_err)?;
    for (idx, para) in src_paras.iter().enumerate() {
        let text = dst_paras
            .insert_container(idx, LoroText::new())
            .map_err(loro_err)?;
        if !para.is_empty() {
            text.insert(0, para).map_err(loro_err)?;
        }
    }
    Ok(())
}

fn apply_delete_slide(doc: &LoroDoc, slide_id: &SlideId) -> Result<Vec<PartPath>, SlidesError> {
    let slides_map = doc.get_map(SLIDES_CONTAINER);
    let slide_entry = read_opt_map(&slides_map, slide_id.as_str())
        .ok_or_else(|| SlidesError::SlideNotFound(slide_id.clone()))?;

    let main_part = read_main_part(doc)?;
    let pres_rels_path = main_part.rels_part_path();
    let slide_path = PartPath::parse(&read_string(&slide_entry, FIELD_PART_PATH)?)?;
    let rel_id = read_string(&slide_entry, FIELD_REL_ID)?;

    // 1. Remove slide from `slides`, `shapeTexts`, and `slideOrder`.
    slides_map.delete(slide_id.as_str()).map_err(loro_err)?;
    let shape_texts_map = doc.get_map(SHAPE_TEXTS_CONTAINER);
    shape_texts_map
        .delete(slide_id.as_str())
        .map_err(loro_err)?;

    let slide_order = doc.get_movable_list(SLIDE_ORDER_CONTAINER);
    let mut idx = slide_order.len();
    while idx > 0 {
        idx -= 1;
        if let Some(ValueOrContainer::Value(LoroValue::String(s))) = slide_order.get(idx)
            && s.as_str() == slide_id.as_str()
        {
            slide_order.delete(idx, 1).map_err(loro_err)?;
        }
    }

    // 2. Remove the slide's relationship from presentation.xml.rels (case-insensitive lookup).
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let actual_pres_rels_path =
        if let Some(pres_rels_key) = find_opc_map_key(&rels_map, &pres_rels_path) {
            if let Some(pres_rels_entry) = read_opt_map(&rels_map, &pres_rels_key)
                && let Ok(entries_map) = read_map(&pres_rels_entry, FIELD_ENTRIES)
            {
                entries_map.delete(&rel_id).map_err(loro_err)?;
            }
            PartPath::parse(&pres_rels_key)?
        } else {
            pres_rels_path.clone()
        };

    let mut touched = vec![main_part, actual_pres_rels_path, slide_path.clone()];

    // 3. Remove the slide's own .rels part if present (case-insensitive lookup).
    let slide_rels_path = slide_path.rels_part_path();
    if let Some(slide_rels_key) = find_opc_map_key(&rels_map, &slide_rels_path) {
        rels_map.delete(&slide_rels_key).map_err(loro_err)?;
        touched.push(PartPath::parse(&slide_rels_key)?);
    }

    // 4. Prune any back-references to the deleted slide from other .rels parts (e.g. notesSlide).
    let mut other_rels_keys: Vec<String> = rels_map.keys().map(|k| k.to_string()).collect();
    other_rels_keys.sort();
    for key in other_rels_keys {
        let Ok(rels_path) = PartPath::parse(&key) else {
            continue;
        };
        if rels_path.eq_opc(&pres_rels_path) {
            continue;
        }
        let Some(source) = rels_path.rels_source() else {
            continue;
        };
        let Some(rels_entry) = read_opt_map(&rels_map, &key) else {
            continue;
        };
        let Ok(entries) = read_rels_entries(&rels_entry) else {
            continue;
        };
        let mut modified = false;
        for rel in entries {
            if let RelationshipTarget::Internal(ref target) = rel.target
                && let Ok(resolved) = source.resolve_target(target)
                && resolved.eq_opc(&slide_path)
            {
                let entries_map = read_map(&rels_entry, FIELD_ENTRIES)?;
                entries_map.delete(rel.id.as_str()).map_err(loro_err)?;
                modified = true;
            }
        }
        if modified {
            touched.push(rels_path);
        }
    }

    touched.push(PartPath::content_types());
    Ok(touched)
}

fn apply_reorder_slide(
    doc: &LoroDoc,
    slide_id: &SlideId,
    to_index: usize,
) -> Result<Vec<PartPath>, SlidesError> {
    let slides_map = doc.get_map(SLIDES_CONTAINER);
    let slide_entry = read_opt_map(&slides_map, slide_id.as_str())
        .ok_or_else(|| SlidesError::SlideNotFound(slide_id.clone()))?;

    let live_ids = live_slide_ids(doc)?;
    let live_len = live_ids.len();
    if to_index >= live_len {
        return Err(SlidesError::SlideIndexOutOfBounds {
            index: to_index,
            len: live_len,
        });
    }

    let slide_order = doc.get_movable_list(SLIDE_ORDER_CONTAINER);
    deduplicate_slide_order(&slide_order)?;

    let from_raw = find_raw_index(&slide_order, slide_id.as_str())
        .ok_or_else(|| SlidesError::SlideNotFound(slide_id.clone()))?;
    let target_slide_id = &live_ids[to_index];
    let to_raw = find_raw_index(&slide_order, target_slide_id.as_str())
        .ok_or_else(|| SlidesError::SlideNotFound(target_slide_id.clone()))?;

    if from_raw != to_raw {
        slide_order.mov(from_raw, to_raw).map_err(loro_err)?;
    }

    // Recompute fractional order key between new neighbors.
    let updated_live = live_slide_ids(doc)?;
    if let Some(pos) = updated_live.iter().position(|id| id == slide_id) {
        let prev_key = pos
            .checked_sub(1)
            .and_then(|i| updated_live.get(i))
            .and_then(|id| read_slide_order_key(&slides_map, id));
        let next_key = updated_live
            .get(pos + 1)
            .and_then(|id| read_slide_order_key(&slides_map, id));
        let new_key = SlideOrderKey::between(prev_key.as_ref(), next_key.as_ref());
        slide_entry
            .insert(FIELD_ORDER_KEY, new_key.as_str())
            .map_err(loro_err)?;
    }

    let main_part = read_main_part(doc)?;
    Ok(vec![main_part])
}

fn apply_replace_media_asset(
    doc: &LoroDoc,
    part_path: &PartPath,
    bytes: &[u8],
    content_type: &ContentType,
    assets: &mut dyn AssetStore,
) -> Result<Vec<PartPath>, SlidesError> {
    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let existing_key = assets_map
        .keys()
        .map(|k| k.to_string())
        .find(|k| PartPath::parse(k).is_ok_and(|p| p.eq_opc(part_path)))
        .ok_or_else(|| SlidesError::AssetNotFound(part_path.clone()))?;

    let existing_json = read_string(&assets_map, &existing_key)?;
    let existing_desc: AssetDescriptor = serde_json::from_str(&existing_json)
        .map_err(|err| SlidesError::CorruptState(err.to_string()))?;

    let new_desc = assets
        .put_asset(bytes, content_type)
        .map_err(opc_core::OpcError::Asset)?;
    let new_json = serde_json::to_string(&new_desc)
        .map_err(|err| SlidesError::CorruptState(err.to_string()))?;
    assets_map
        .insert(&existing_key, new_json.as_str())
        .map_err(loro_err)?;

    let canonical_path = PartPath::parse(&existing_key)?;
    let mut touched = vec![canonical_path];
    if existing_desc.content_type != new_desc.content_type {
        touched.push(PartPath::content_types());
    }
    Ok(touched)
}

fn read_slide_order_key(slides_map: &LoroMap, slide_id: &SlideId) -> Option<SlideOrderKey> {
    let entry = read_opt_map(slides_map, slide_id.as_str())?;
    let raw = read_string(&entry, FIELD_ORDER_KEY).ok()?;
    SlideOrderKey::parse(&raw).ok()
}

fn deduplicate_slide_order(order: &LoroMovableList) -> Result<(), SlidesError> {
    let mut seen = HashSet::new();
    let mut duplicate_indices = Vec::new();
    for idx in 0..order.len() {
        if let Some(ValueOrContainer::Value(LoroValue::String(s))) = order.get(idx)
            && !seen.insert(s.to_string())
        {
            duplicate_indices.push(idx);
        }
    }
    for idx in duplicate_indices.into_iter().rev() {
        order.delete(idx, 1).map_err(loro_err)?;
    }
    Ok(())
}

fn find_raw_index(order: &LoroMovableList, slide_id: &str) -> Option<usize> {
    for idx in 0..order.len() {
        if let Some(ValueOrContainer::Value(LoroValue::String(s))) = order.get(idx)
            && s.as_str() == slide_id
        {
            return Some(idx);
        }
    }
    None
}

fn raw_insert_index_for_live_pos(
    order: &LoroMovableList,
    live_ids: &[SlideId],
    live_pos: usize,
) -> usize {
    match live_ids.get(live_pos) {
        Some(next_id) => find_raw_index(order, next_id.as_str()).unwrap_or(order.len()),
        None => order.len(),
    }
}

#[cfg(test)]
mod test;
