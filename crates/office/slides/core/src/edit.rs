//! Typed PresentationML edit operations applied atomically to canonical Format 3
//! `pptx_engine::collab` [`loro::LoroDoc`] containers.

use std::collections::{BTreeMap, BTreeSet};

use loro::LoroDoc;
use opc_core::{
    AssetDescriptor, AssetStore, ContentType, EditSummary, OpcError, PartPath, ValidationError,
};
use pptx_engine::Presentation;
use pptx_engine::collab::{
    CollabChange, Entries, EntryChange, KEY_SEPARATOR, assets as pptx_assets, container,
};
use pptx_engine::edit::{EditOp, TextPos};
use pptx_engine::font::FontDb;
use serde::{Deserialize, Serialize};

use crate::error::SlidesError;
use crate::schema::{
    derive_id_seed, derive_seed, extract_slide_shapes, find_main_part, live_slides, map_pptx_error,
};
use crate::types::{ShapeId, SlideId};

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
    /// Inserts `text` at a Unicode scalar offset inside a shape paragraph's rich-text body.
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
    /// Duplicates an existing slide (including its shapes and non-comments relationships) under
    /// `new_slide_id`, allocating a collision-resistant part path and `RelId`.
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
    let entries = pptx_engine::collab::loro::read_entries(doc).map_err(map_pptx_error)?;
    if !entries.is_seeded() {
        return Err(SlidesError::CorruptState(
            "missing pptxMeta.format in slides room".to_owned(),
        ));
    }

    let main_part = find_main_part(&entries)?;
    let seed = derive_seed(doc);

    let (changes, touched) = match op {
        SlideEditOp::ReplaceShapeText {
            slide_id,
            shape_id,
            paragraphs,
        } => apply_replace_shape_text(&entries, &main_part, seed, slide_id, shape_id, paragraphs)?,
        SlideEditOp::InsertText {
            slide_id,
            shape_id,
            paragraph_index,
            char_offset,
            text,
        } => apply_insert_text(
            &entries,
            &main_part,
            seed,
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
            &entries,
            &main_part,
            seed,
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
        } => apply_duplicate_slide(
            &entries,
            &main_part,
            derive_id_seed(new_slide_id.as_str()),
            source_slide_id,
            new_slide_id,
            *insert_at,
            assets,
        )?,
        SlideEditOp::DeleteSlide { slide_id } => {
            apply_delete_slide(&entries, &main_part, seed, slide_id)?
        }
        SlideEditOp::ReorderSlide { slide_id, to_index } => {
            apply_reorder_slide(&entries, &main_part, seed, slide_id, *to_index)?
        }
        SlideEditOp::ReplaceMediaAsset {
            part_path,
            bytes,
            content_type,
        } => apply_replace_media_asset(&entries, part_path, bytes, content_type, assets)?,
    };

    let offloaded = if matches!(op, SlideEditOp::ReplaceMediaAsset { .. }) {
        changes
    } else {
        pptx_assets::offload(changes, &entries, assets).map_err(map_pptx_error)?
    };
    pptx_engine::collab::loro::write_changes(doc, &offloaded).map_err(map_pptx_error)?;
    doc.commit();

    Ok(EditSummary {
        touched_parts: touched,
        version: format!("{:?}", doc.oplog_vv()),
    })
}

fn lookup_slide_and_shape(
    entries: &Entries,
    main_part: &PartPath,
    slide_id: &SlideId,
    shape_id: &ShapeId,
) -> Result<(u32, u32, PartPath, Vec<String>), SlidesError> {
    let slides = live_slides(entries, main_part)?;
    let slide = slides
        .into_iter()
        .find(|s| &s.slide_id == slide_id)
        .ok_or_else(|| SlidesError::SlideNotFound(slide_id.clone()))?;
    let slide_u32 = slide
        .slide_id
        .ooxml_numeric_id()
        .ok_or_else(|| SlidesError::SlideNotFound(slide_id.clone()))?;

    let shapes = extract_slide_shapes(entries, slide.part_path.as_str())?;
    let shape = shapes
        .into_iter()
        .find(|s| &s.shape_id == shape_id)
        .ok_or_else(|| SlidesError::ShapeNotFound {
            slide_id: slide_id.clone(),
            shape_id: shape_id.clone(),
        })?;
    let base_shape = shape
        .shape_id
        .as_str()
        .split('~')
        .next()
        .unwrap_or(shape.shape_id.as_str());
    let shape_u32 = base_shape
        .parse::<u32>()
        .map_err(|_| SlidesError::ShapeNotFound {
            slide_id: slide_id.clone(),
            shape_id: shape_id.clone(),
        })?;

    Ok((slide_u32, shape_u32, slide.part_path, shape.paragraphs))
}

fn apply_replace_shape_text(
    entries: &Entries,
    main_part: &PartPath,
    seed: u64,
    slide_id: &SlideId,
    shape_id: &ShapeId,
    paragraphs: &[String],
) -> Result<(Vec<CollabChange>, Vec<PartPath>), SlidesError> {
    let (slide_u32, shape_u32, slide_path, _) =
        lookup_slide_and_shape(entries, main_part, slide_id, shape_id)?;

    let mut pres =
        Presentation::from_entries_with_raw_assets(entries.clone(), seed, &BTreeMap::new())
            .map_err(map_pptx_error)?;
    let fonts = FontDb::new();
    pres.apply(
        &[EditOp::SetText {
            slide: slide_u32,
            shape: shape_u32,
            cell: None,
            text: paragraphs.join("\n"),
        }],
        &fonts,
    )
    .map_err(map_pptx_error)?;

    let changes = pres.collab_changes().map_err(map_pptx_error)?;
    Ok((changes, vec![slide_path]))
}

#[expect(
    clippy::too_many_arguments,
    reason = "maps all SlideEditOp::InsertText fields directly"
)]
fn apply_insert_text(
    entries: &Entries,
    main_part: &PartPath,
    seed: u64,
    slide_id: &SlideId,
    shape_id: &ShapeId,
    paragraph_index: usize,
    char_offset: usize,
    text: &str,
) -> Result<(Vec<CollabChange>, Vec<PartPath>), SlidesError> {
    let (slide_u32, shape_u32, slide_path, paragraphs) =
        lookup_slide_and_shape(entries, main_part, slide_id, shape_id)?;

    let Some(para) = paragraphs.get(paragraph_index) else {
        return Err(SlidesError::ParagraphOutOfBounds {
            slide_id: slide_id.clone(),
            shape_id: shape_id.clone(),
            paragraph_index,
            paragraph_count: paragraphs.len(),
        });
    };
    let current_len = para.chars().count();
    if char_offset > current_len {
        return Err(SlidesError::CharOffsetOutOfBounds {
            offset: char_offset,
            end: char_offset,
            len: current_len,
        });
    }

    let mut pres =
        Presentation::from_entries_with_raw_assets(entries.clone(), seed, &BTreeMap::new())
            .map_err(map_pptx_error)?;
    let fonts = FontDb::new();
    pres.apply(
        &[EditOp::InsertText {
            slide: slide_u32,
            shape: shape_u32,
            cell: None,
            at: TextPos {
                paragraph: paragraph_index,
                offset: char_offset,
            },
            text: text.to_owned(),
        }],
        &fonts,
    )
    .map_err(map_pptx_error)?;

    let changes = pres.collab_changes().map_err(map_pptx_error)?;
    Ok((changes, vec![slide_path]))
}

#[expect(
    clippy::too_many_arguments,
    reason = "maps all SlideEditOp::DeleteText fields directly"
)]
fn apply_delete_text(
    entries: &Entries,
    main_part: &PartPath,
    seed: u64,
    slide_id: &SlideId,
    shape_id: &ShapeId,
    paragraph_index: usize,
    char_offset: usize,
    len: usize,
) -> Result<(Vec<CollabChange>, Vec<PartPath>), SlidesError> {
    let (slide_u32, shape_u32, slide_path, paragraphs) =
        lookup_slide_and_shape(entries, main_part, slide_id, shape_id)?;

    let Some(para) = paragraphs.get(paragraph_index) else {
        return Err(SlidesError::ParagraphOutOfBounds {
            slide_id: slide_id.clone(),
            shape_id: shape_id.clone(),
            paragraph_index,
            paragraph_count: paragraphs.len(),
        });
    };
    let current_len = para.chars().count();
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

    if len == 0 {
        return Ok((Vec::new(), vec![slide_path]));
    }

    let mut pres =
        Presentation::from_entries_with_raw_assets(entries.clone(), seed, &BTreeMap::new())
            .map_err(map_pptx_error)?;
    let fonts = FontDb::new();
    pres.apply(
        &[EditOp::DeleteText {
            slide: slide_u32,
            shape: shape_u32,
            cell: None,
            start: TextPos {
                paragraph: paragraph_index,
                offset: char_offset,
            },
            end: TextPos {
                paragraph: paragraph_index,
                offset: end,
            },
        }],
        &fonts,
    )
    .map_err(map_pptx_error)?;

    let changes = pres.collab_changes().map_err(map_pptx_error)?;
    Ok((changes, vec![slide_path]))
}

fn apply_duplicate_slide(
    entries: &Entries,
    main_part: &PartPath,
    seed: u64,
    source_slide_id: &SlideId,
    new_slide_id: &SlideId,
    insert_at: Option<usize>,
    assets: &dyn AssetStore,
) -> Result<(Vec<CollabChange>, Vec<PartPath>), SlidesError> {
    if entries
        .map(container::SLIDES)
        .contains_key(new_slide_id.as_str())
    {
        return Err(SlidesError::DuplicateSlideId(new_slide_id.clone()));
    }

    let slides = live_slides(entries, main_part)?;
    let source = slides
        .iter()
        .find(|s| &s.slide_id == source_slide_id)
        .ok_or_else(|| SlidesError::SlideNotFound(source_slide_id.clone()))?;
    let source_u32 = source
        .slide_id
        .ooxml_numeric_id()
        .ok_or_else(|| SlidesError::SlideNotFound(source_slide_id.clone()))?;
    if new_slide_id.ooxml_numeric_id().is_none() {
        return Err(SlidesError::Validation(ValidationError::InvalidFormat {
            kind: "SlideId",
            reason: "OOXML slide id must be within 256..=2147483647",
        }));
    }

    // Hydrate `opcAssets` part names so `pptx_engine`'s `copy_part_tree` sees shared targets
    // (images, media, fonts) as existing parts and preserves their relationships on the copy.
    // Parts absent from `assets` (for example in `office_runtime`'s upload-only store) get empty
    // placeholder bytes; because shared targets are never modified, `collab_changes()` ignores
    // them completely.
    let mut raw_assets = BTreeMap::new();
    for (part_name, value) in entries.map(container::OPC_ASSETS) {
        let bytes = serde_json::from_str::<AssetDescriptor>(value)
            .ok()
            .and_then(|desc| assets.get_asset(&desc.blob_ref, &desc.sha256).ok())
            .unwrap_or_default();
        raw_assets.insert(part_name.clone(), bytes);
    }

    let mut pres = Presentation::from_entries_with_raw_assets(entries.clone(), seed, &raw_assets)
        .map_err(map_pptx_error)?;
    let fonts = FontDb::new();
    let result = pres
        .apply(&[EditOp::DuplicateSlide { slide: source_u32 }], &fonts)
        .map_err(map_pptx_error)?;

    let generated_id = result
        .created
        .iter()
        .find(|c| c.shape.is_none() && c.section.is_none())
        .map(|c| c.slide)
        .ok_or_else(|| {
            SlidesError::CorruptState("DuplicateSlide did not report a created slide id".to_owned())
        })?;

    if let Some(target_idx) = insert_at {
        let clamped = target_idx.min(pres.slides().len().saturating_sub(1));
        pres.apply(
            &[EditOp::MoveSlide {
                slide: generated_id,
                to: clamped,
            }],
            &fonts,
        )
        .map_err(map_pptx_error)?;
    }

    let mut changes = pres.collab_changes().map_err(map_pptx_error)?;
    let generated_str = generated_id.to_string();
    let wanted_str = new_slide_id.as_str();
    if generated_str != wanted_str {
        rename_slide_id_in_changes(&mut changes, main_part.as_str(), &generated_str, wanted_str);
    }

    let touched = touched_parts_from_changes(&changes, main_part);
    Ok((changes, touched))
}

fn rename_slide_id_in_changes(
    changes: &mut [CollabChange],
    main_part: &str,
    from_id: &str,
    to_id: &str,
) {
    let old_section_attr = format!("id=\"{from_id}\"");
    let new_section_attr = format!("id=\"{to_id}\"");
    for change in changes {
        let CollabChange::Entry(entry) = change else {
            continue;
        };
        if (entry.container == container::SLIDES || entry.container == container::SLIDE_ORDER)
            && entry.key == from_id
        {
            entry.key = to_id.to_owned();
        } else if entry.container == container::PARTS
            && entry.key.eq_ignore_ascii_case(main_part)
            && let Some(ref mut xml) = entry.value
        {
            *xml = xml.replace(&old_section_attr, &new_section_attr);
        }
    }
}

fn apply_delete_slide(
    entries: &Entries,
    main_part: &PartPath,
    seed: u64,
    slide_id: &SlideId,
) -> Result<(Vec<CollabChange>, Vec<PartPath>), SlidesError> {
    let slides = live_slides(entries, main_part)?;
    let target = slides
        .iter()
        .find(|s| &s.slide_id == slide_id)
        .ok_or_else(|| SlidesError::SlideNotFound(slide_id.clone()))?;
    let slide_u32 = target
        .slide_id
        .ooxml_numeric_id()
        .ok_or_else(|| SlidesError::SlideNotFound(slide_id.clone()))?;

    let mut pres =
        Presentation::from_entries_with_raw_assets(entries.clone(), seed, &BTreeMap::new())
            .map_err(map_pptx_error)?;
    let fonts = FontDb::new();
    pres.apply(&[EditOp::DeleteSlide { slide: slide_u32 }], &fonts)
        .map_err(map_pptx_error)?;

    let changes = pres.collab_changes().map_err(map_pptx_error)?;
    let touched = touched_parts_from_changes(&changes, main_part);
    Ok((changes, touched))
}

fn apply_reorder_slide(
    entries: &Entries,
    main_part: &PartPath,
    seed: u64,
    slide_id: &SlideId,
    to_index: usize,
) -> Result<(Vec<CollabChange>, Vec<PartPath>), SlidesError> {
    let slides = live_slides(entries, main_part)?;
    let target = slides
        .iter()
        .find(|s| &s.slide_id == slide_id)
        .ok_or_else(|| SlidesError::SlideNotFound(slide_id.clone()))?;
    if to_index >= slides.len() {
        return Err(SlidesError::SlideIndexOutOfBounds {
            index: to_index,
            len: slides.len(),
        });
    }
    let slide_u32 = target
        .slide_id
        .ooxml_numeric_id()
        .ok_or_else(|| SlidesError::SlideNotFound(slide_id.clone()))?;

    let mut pres =
        Presentation::from_entries_with_raw_assets(entries.clone(), seed, &BTreeMap::new())
            .map_err(map_pptx_error)?;
    let fonts = FontDb::new();
    pres.apply(
        &[EditOp::MoveSlide {
            slide: slide_u32,
            to: to_index,
        }],
        &fonts,
    )
    .map_err(map_pptx_error)?;

    let changes = pres.collab_changes().map_err(map_pptx_error)?;
    Ok((changes, vec![main_part.clone()]))
}

fn apply_replace_media_asset(
    entries: &Entries,
    part_path: &PartPath,
    bytes: &[u8],
    content_type: &ContentType,
    assets: &mut dyn AssetStore,
) -> Result<(Vec<CollabChange>, Vec<PartPath>), SlidesError> {
    let existing_key = entries
        .map(container::OPC_ASSETS)
        .keys()
        .find(|k| PartPath::parse(k).is_ok_and(|p| p.eq_opc(part_path)))
        .cloned()
        .ok_or_else(|| SlidesError::AssetNotFound(part_path.clone()))?;

    let existing_json = entries
        .get(container::OPC_ASSETS, &existing_key)
        .ok_or_else(|| SlidesError::AssetNotFound(part_path.clone()))?;
    let existing_desc: AssetDescriptor = serde_json::from_str(existing_json)
        .map_err(|err| SlidesError::CorruptState(err.to_string()))?;

    let new_desc = assets
        .put_asset(bytes, content_type)
        .map_err(OpcError::Asset)?;
    let new_json = serde_json::to_string(&new_desc)
        .map_err(|err| SlidesError::CorruptState(err.to_string()))?;

    let mut changes = vec![CollabChange::Entry(EntryChange {
        container: container::OPC_ASSETS.to_owned(),
        key: existing_key.clone(),
        value: Some(new_json),
    })];

    let canonical_path = PartPath::parse(&existing_key)?;
    let mut touched = vec![canonical_path];
    if existing_desc.content_type != new_desc.content_type {
        changes.push(CollabChange::Entry(EntryChange {
            container: container::TYPES.to_owned(),
            key: format!("override{KEY_SEPARATOR}{existing_key}"),
            value: Some(new_desc.content_type.as_str().to_owned()),
        }));
        touched.push(PartPath::content_types());
    }

    Ok((changes, touched))
}

fn touched_parts_from_changes(changes: &[CollabChange], main_part: &PartPath) -> Vec<PartPath> {
    let mut parts: BTreeSet<PartPath> = BTreeSet::new();
    for change in changes {
        match change {
            CollabChange::Text(text_change) => {
                if let Some((part, _)) = text_change.text.split_once(KEY_SEPARATOR)
                    && let Ok(path) = PartPath::parse(part)
                {
                    parts.insert(path);
                }
            }
            CollabChange::Entry(entry) => match entry.container.as_str() {
                container::PARTS | container::OPC_ASSETS => {
                    if let Ok(path) = PartPath::parse(&entry.key) {
                        parts.insert(path);
                    }
                }
                container::RELS | container::SHAPES | container::SHAPE_ORDER => {
                    if let Some((part, _)) = entry.key.split_once(KEY_SEPARATOR)
                        && let Ok(path) = PartPath::parse(part)
                    {
                        parts.insert(path);
                    }
                }
                container::SLIDES | container::SLIDE_ORDER => {
                    parts.insert(main_part.clone());
                }
                container::TYPES => {
                    parts.insert(PartPath::content_types());
                }
                _ => {}
            },
        }
    }
    parts.into_iter().collect()
}

#[cfg(test)]
mod test;
