//! Typed WordprocessingML / Lexical edit operations applied atomically to canonical v3
//! `docx_engine::collab` [`loro::LoroDoc`] containers (`wordBlocks`, `opcAssets`, `wordTypes`).

use std::collections::HashSet;

use docx_engine::collab::loro::read_state_with_assets;
use docx_engine::collab::{KEY_SEPARATOR, order_between};
use docx_engine::model::content::{OBJECT_CHAR, key as content_key};
use loro::{LoroDoc, LoroMap, LoroText, TextDelta};
use opc_core::{AssetDescriptor, AssetStore, ContentType, EditSummary, PartPath};
use serde::{Deserialize, Serialize};

use crate::error::WordError;
use crate::schema::{
    BLOCKS_CONTAINER, OPC_ASSETS_CONTAINER, TYPES_CONTAINER, configure_text_styles, find_main_part,
    find_opc_map_key, loro_err, map_docx_error, read_opt_map, read_opt_string, read_string,
    read_text, sorted_top_level_blocks,
};
use crate::types::{BlockId, HeadingLevel};

/// Typed, CRDT-safe edit operations supported by [`crate::WordEngine`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WordEditOp {
    /// Inserts `text` at a Unicode scalar offset inside a block's [`LoroText`] container.
    ///
    /// Concurrent `InsertText` operations from multiple peers on the same block merge
    /// character-by-character without losing keystrokes.
    InsertText {
        /// Target block identifier.
        block_id: BlockId,
        /// Zero-based Unicode scalar offset within the block's text.
        char_offset: usize,
        /// UTF-8 text to insert.
        text: String,
    },
    /// Deletes `len` Unicode scalar characters starting at `char_offset` in a block's text.
    DeleteText {
        /// Target block identifier.
        block_id: BlockId,
        /// Zero-based Unicode scalar start offset.
        char_offset: usize,
        /// Number of Unicode scalar characters to delete.
        len: usize,
    },
    /// Replaces the entire text content of a text-bearing block.
    ReplaceBlockText {
        /// Target block identifier.
        block_id: BlockId,
        /// Replacement plain UTF-8 text.
        text: String,
    },
    /// Sets (`Some(1..=6)`) or clears (`None`, converting to a plain paragraph) a block's heading level.
    SetHeadingLevel {
        /// Target block identifier.
        block_id: BlockId,
        /// New heading level (`1..=6`), or `None` to convert to a plain paragraph.
        level: Option<u8>,
    },
    /// Inserts a new paragraph or heading block at `insert_at` (or appends at the end when `None`).
    InsertParagraph {
        /// Fresh unique identifier for the new block.
        new_block_id: BlockId,
        /// Initial UTF-8 text content of the block.
        text: String,
        /// Optional heading level (`1..=6`); `None` inserts a plain paragraph.
        heading_level: Option<u8>,
        /// Optional zero-based insertion index among live top-level blocks (defaults to end).
        insert_at: Option<usize>,
    },
    /// Deletes a block (and any nested descendants) from the document body.
    DeleteBlock {
        /// Block to remove.
        block_id: BlockId,
    },
    /// Moves a live top-level block to a new zero-based index in document flow order.
    ReorderBlock {
        /// Block to move.
        block_id: BlockId,
        /// Destination zero-based index among live top-level blocks.
        to_index: usize,
    },
    /// Replaces an existing offloaded binary media/font part through [`AssetStore`].
    ReplaceMediaAsset {
        /// Canonical OPC path of the binary part (for example `/word/media/image1.png`).
        part_path: PartPath,
        /// New raw binary payload bytes.
        bytes: Vec<u8>,
        /// Content type of the replacement payload.
        content_type: ContentType,
    },
}

/// Applies a single [`WordEditOp`] to `doc`, commits the Loro transaction, and returns an
/// [`EditSummary`] naming every OPC part affected.
pub fn apply_word_edit(
    doc: &LoroDoc,
    op: &WordEditOp,
    assets: &mut dyn AssetStore,
) -> Result<EditSummary, WordError> {
    configure_text_styles(doc);

    let touched = match op {
        WordEditOp::InsertText {
            block_id,
            char_offset,
            text,
        } => apply_insert_text(doc, block_id, *char_offset, text)?,
        WordEditOp::DeleteText {
            block_id,
            char_offset,
            len,
        } => apply_delete_text(doc, block_id, *char_offset, *len)?,
        WordEditOp::ReplaceBlockText { block_id, text } => {
            apply_replace_block_text(doc, block_id, text)?
        }
        WordEditOp::SetHeadingLevel { block_id, level } => {
            apply_set_heading_level(doc, block_id, *level)?
        }
        WordEditOp::InsertParagraph {
            new_block_id,
            text,
            heading_level,
            insert_at,
        } => apply_insert_paragraph(doc, new_block_id, text, *heading_level, *insert_at)?,
        WordEditOp::DeleteBlock { block_id } => apply_delete_block(doc, block_id)?,
        WordEditOp::ReorderBlock { block_id, to_index } => {
            apply_reorder_block(doc, block_id, *to_index)?
        }
        WordEditOp::ReplaceMediaAsset {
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

fn read_main_part(doc: &LoroDoc) -> Result<PartPath, WordError> {
    let state = read_state_with_assets(doc).map_err(map_docx_error)?;
    find_main_part(&state.parts)
}

fn lookup_editable_paragraph(
    doc: &LoroDoc,
    block_id: &BlockId,
) -> Result<(PartPath, LoroMap, LoroText), WordError> {
    let main_part = read_main_part(doc)?;
    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    let entry = read_opt_map(&blocks_map, block_id.as_str())
        .ok_or_else(|| WordError::BlockNotFound(block_id.clone()))?;
    let kind = read_string(&entry, "k")?;
    if kind != "p" {
        return Err(WordError::UnsupportedBlockOperation {
            block_id: block_id.clone(),
            kind,
        });
    }
    let text = read_text(&entry, "t")?;
    let props = read_opt_string(&entry, "x").unwrap_or_default();
    if is_non_text_paragraph(&props, &text) {
        return Err(WordError::UnsupportedBlockOperation {
            block_id: block_id.clone(),
            kind: "non_text_paragraph".to_owned(),
        });
    }
    Ok((main_part, entry, text))
}

fn is_non_text_paragraph(props_xml: &str, text: &LoroText) -> bool {
    let raw = text.to_string();
    let trimmed_non_obj: String = raw.chars().filter(|&c| c != OBJECT_CHAR).collect();
    if trimmed_non_obj.trim().is_empty() {
        if props_xml.contains("pBdr") && props_xml.contains("bottom") {
            return true;
        }
        if raw.contains(OBJECT_CHAR) {
            return true;
        }
    }
    false
}

fn apply_insert_text(
    doc: &LoroDoc,
    block_id: &BlockId,
    char_offset: usize,
    text_to_insert: &str,
) -> Result<Vec<PartPath>, WordError> {
    let (main_part, _entry, text) = lookup_editable_paragraph(doc, block_id)?;
    let current_len = text.len_unicode();
    if char_offset > current_len {
        return Err(WordError::CharOffsetOutOfBounds {
            offset: char_offset,
            end: char_offset,
            len: current_len,
        });
    }
    if !text_to_insert.is_empty() {
        text.insert(char_offset, text_to_insert).map_err(loro_err)?;
    }
    Ok(vec![main_part])
}

fn apply_delete_text(
    doc: &LoroDoc,
    block_id: &BlockId,
    char_offset: usize,
    len: usize,
) -> Result<Vec<PartPath>, WordError> {
    let (main_part, _entry, text) = lookup_editable_paragraph(doc, block_id)?;
    let current_len = text.len_unicode();
    let end = char_offset
        .checked_add(len)
        .ok_or(WordError::CharOffsetOutOfBounds {
            offset: char_offset,
            end: usize::MAX,
            len: current_len,
        })?;
    if end > current_len {
        return Err(WordError::CharOffsetOutOfBounds {
            offset: char_offset,
            end,
            len: current_len,
        });
    }
    if len > 0 {
        text.delete(char_offset, len).map_err(loro_err)?;
    }
    Ok(vec![main_part])
}

fn apply_replace_block_text(
    doc: &LoroDoc,
    block_id: &BlockId,
    replacement: &str,
) -> Result<Vec<PartPath>, WordError> {
    let (main_part, _entry, text) = lookup_editable_paragraph(doc, block_id)?;
    let inherited_delta = text.to_delta().into_iter().find_map(|op| match op {
        TextDelta::Insert {
            attributes: Some(mut attrs),
            ..
        } => {
            attrs.retain(|k, _| {
                if k == content_key::OBJ || k == content_key::INSTR || k == content_key::WRAP {
                    return false;
                }
                if let Some(prop) = k.strip_prefix("r:") {
                    let local = prop.rsplit_once(':').map_or(prop, |(_, l)| l);
                    if matches!(
                        local,
                        "b" | "bCs" | "i" | "iCs" | "strike" | "dstrike" | "u" | "vertAlign"
                    ) {
                        return false;
                    }
                }
                true
            });
            (!attrs.is_empty()).then_some(attrs)
        }
        _ => None,
    });
    let old_len = text.len_unicode();
    if old_len > 0 {
        text.delete(0, old_len).map_err(loro_err)?;
    }
    if !replacement.is_empty() {
        text.apply_delta(&[TextDelta::Insert {
            insert: replacement.to_owned(),
            attributes: inherited_delta,
        }])
        .map_err(loro_err)?;
    }
    Ok(vec![main_part])
}

fn apply_set_heading_level(
    doc: &LoroDoc,
    block_id: &BlockId,
    level: Option<u8>,
) -> Result<Vec<PartPath>, WordError> {
    let validated = match level {
        Some(lvl) => Some(HeadingLevel::new(lvl).map_err(|_| WordError::InvalidHeadingLevel(lvl))?),
        None => None,
    };

    let (main_part, entry, _text) = lookup_editable_paragraph(doc, block_id)?;
    let current_props = read_opt_string(&entry, "x").unwrap_or_default();
    let updated_props = rewrite_p_style(&current_props, validated.map(|l| l.wml_style_id()));
    entry
        .insert("x", updated_props.as_str())
        .map_err(loro_err)?;
    Ok(vec![main_part])
}

fn rewrite_p_style(props_xml: &str, new_style: Option<&str>) -> String {
    let stripped = strip_p_style_tag(props_xml);
    let Some(style_id) = new_style else {
        return if stripped == "<w:pPr></w:pPr>" || stripped == "<w:pPr/>" {
            String::new()
        } else {
            stripped
        };
    };

    let style_el = format!(r#"<w:pStyle w:val="{style_id}"/>"#);
    if stripped.is_empty() {
        return format!("<w:pPr>{style_el}</w:pPr>");
    }
    if let Some(idx) = stripped.find('>') {
        if stripped[..=idx].ends_with("/>") {
            let open = &stripped[..idx - 1];
            return format!("{open}>{style_el}</w:pPr>");
        }
        let mut out = String::with_capacity(stripped.len() + style_el.len());
        out.push_str(&stripped[..=idx]);
        out.push_str(&style_el);
        out.push_str(&stripped[idx + 1..]);
        return out;
    }
    format!("<w:pPr>{style_el}</w:pPr>")
}

fn strip_p_style_tag(xml: &str) -> String {
    let mut out = xml.to_owned();
    for needle in ["<w:pStyle", "<pStyle"] {
        while let Some(start) = out.find(needle) {
            let rest = &out[start..];
            if let Some(end_self) = rest.find("/>") {
                let tag_end = rest.find('>').unwrap_or(end_self);
                if tag_end == end_self + 1 {
                    out.replace_range(start..start + end_self + 2, "");
                    continue;
                }
            }
            if let Some(close_idx) = rest.find("</w:pStyle>") {
                out.replace_range(start..start + close_idx + "</w:pStyle>".len(), "");
            } else if let Some(close_idx) = rest.find("</pStyle>") {
                out.replace_range(start..start + close_idx + "</pStyle>".len(), "");
            } else {
                break;
            }
        }
    }
    out
}

fn apply_insert_paragraph(
    doc: &LoroDoc,
    new_block_id: &BlockId,
    text_content: &str,
    heading_level: Option<u8>,
    insert_at: Option<usize>,
) -> Result<Vec<PartPath>, WordError> {
    let validated_heading = match heading_level {
        Some(lvl) => Some(HeadingLevel::new(lvl).map_err(|_| WordError::InvalidHeadingLevel(lvl))?),
        None => None,
    };

    let state = read_state_with_assets(doc).map_err(map_docx_error)?;
    let main_part = find_main_part(&state.parts)?;

    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    if read_opt_map(&blocks_map, new_block_id.as_str()).is_some() {
        return Err(WordError::DuplicateBlockId(new_block_id.clone()));
    }

    let top = sorted_top_level_blocks(&state);
    let target_idx = match insert_at {
        Some(idx) if idx > top.len() => {
            return Err(WordError::BlockIndexOutOfBounds {
                index: idx,
                len: top.len(),
            });
        }
        Some(idx) => idx,
        None => top.len(),
    };

    let before = target_idx
        .checked_sub(1)
        .and_then(|i| top.get(i))
        .map(|b| b.o.as_str());
    let after = top.get(target_idx).map(|b| b.o.as_str());
    let order_key = order_between(before, after);

    let props = match validated_heading {
        Some(lvl) => format!(
            r#"<w:pPr><w:pStyle w:val="{}"/></w:pPr>"#,
            lvl.wml_style_id()
        ),
        None => String::new(),
    };

    let entry = blocks_map
        .insert_container(new_block_id.as_str(), LoroMap::new())
        .map_err(loro_err)?;
    entry.insert("k", "p").map_err(loro_err)?;
    entry.insert("p", "").map_err(loro_err)?;
    entry.insert("o", order_key.as_str()).map_err(loro_err)?;
    entry.insert("a", "").map_err(loro_err)?;
    entry.insert("x", props.as_str()).map_err(loro_err)?;
    let text_container = entry
        .insert_container("t", LoroText::new())
        .map_err(loro_err)?;
    if !text_content.is_empty() {
        text_container.insert(0, text_content).map_err(loro_err)?;
    }

    Ok(vec![main_part])
}

fn apply_delete_block(doc: &LoroDoc, block_id: &BlockId) -> Result<Vec<PartPath>, WordError> {
    let state = read_state_with_assets(doc).map_err(map_docx_error)?;
    let main_part = find_main_part(&state.parts)?;

    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    if read_opt_map(&blocks_map, block_id.as_str()).is_none() {
        return Err(WordError::BlockNotFound(block_id.clone()));
    }

    // Collect the target block plus any nested descendants (tables/rows/cells/SDTs).
    let mut to_remove: HashSet<String> = HashSet::new();
    to_remove.insert(block_id.as_str().to_owned());
    loop {
        let mut added = false;
        for b in &state.blocks {
            if to_remove.contains(&b.p) && to_remove.insert(b.id.as_str().to_owned()) {
                added = true;
            }
        }
        if !added {
            break;
        }
    }

    for id in to_remove {
        blocks_map.delete(&id).map_err(loro_err)?;
    }

    Ok(vec![main_part])
}

fn apply_reorder_block(
    doc: &LoroDoc,
    block_id: &BlockId,
    to_index: usize,
) -> Result<Vec<PartPath>, WordError> {
    let state = read_state_with_assets(doc).map_err(map_docx_error)?;
    let main_part = find_main_part(&state.parts)?;

    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    let entry = read_opt_map(&blocks_map, block_id.as_str())
        .ok_or_else(|| WordError::BlockNotFound(block_id.clone()))?;

    let top = sorted_top_level_blocks(&state);
    if to_index >= top.len() {
        return Err(WordError::BlockIndexOutOfBounds {
            index: to_index,
            len: top.len(),
        });
    }

    let current_pos = top
        .iter()
        .position(|b| b.id.as_str() == block_id.as_str())
        .ok_or_else(|| WordError::BlockNotFound(block_id.clone()))?;
    if current_pos == to_index {
        return Ok(vec![main_part]);
    }

    let others: Vec<_> = top
        .into_iter()
        .filter(|b| b.id.as_str() != block_id.as_str())
        .collect();
    let before = to_index
        .checked_sub(1)
        .and_then(|i| others.get(i))
        .map(|b| b.o.as_str());
    let after = others.get(to_index).map(|b| b.o.as_str());
    let new_order = order_between(before, after);
    entry.insert("o", new_order.as_str()).map_err(loro_err)?;

    Ok(vec![main_part])
}

fn apply_replace_media_asset(
    doc: &LoroDoc,
    part_path: &PartPath,
    bytes: &[u8],
    content_type: &ContentType,
    assets: &mut dyn AssetStore,
) -> Result<Vec<PartPath>, WordError> {
    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let existing_key = find_opc_map_key(&assets_map, part_path)
        .ok_or_else(|| WordError::AssetNotFound(part_path.clone()))?;

    let existing_json = read_string(&assets_map, &existing_key)?;
    let existing_desc: AssetDescriptor = serde_json::from_str(&existing_json)
        .map_err(|err| WordError::CorruptState(err.to_string()))?;

    let new_desc = assets
        .put_asset(bytes, content_type)
        .map_err(opc_core::OpcError::Asset)?;
    let new_json =
        serde_json::to_string(&new_desc).map_err(|err| WordError::CorruptState(err.to_string()))?;
    assets_map
        .insert(&existing_key, new_json.as_str())
        .map_err(loro_err)?;

    let canonical_path = PartPath::parse(&existing_key)?;
    let mut touched = vec![canonical_path.clone()];
    if existing_desc.content_type != new_desc.content_type {
        let types_map = doc.get_map(TYPES_CONTAINER);
        let override_key = format!("override{KEY_SEPARATOR}{}", canonical_path.as_str());
        types_map
            .insert(&override_key, new_desc.content_type.as_str())
            .map_err(loro_err)?;
        touched.push(PartPath::content_types());
    }
    Ok(touched)
}

#[cfg(test)]
mod test;
