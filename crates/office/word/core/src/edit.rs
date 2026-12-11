//! Typed WordprocessingML / Lexical edit operations applied atomically to [`loro::LoroDoc`].

use loro::{LoroDoc, LoroMap, LoroMovableList, LoroText, LoroValue, ValueOrContainer};
use opc_core::{AssetDescriptor, AssetStore, ContentType, EditSummary, PartPath};
use serde::{Deserialize, Serialize};

use crate::error::WordError;
use crate::schema::{
    BLOCK_ORDER_CONTAINER, BLOCKS_CONTAINER, FIELD_BLOCK_ID, FIELD_CODE_LANGUAGE,
    FIELD_HEADING_LEVEL, FIELD_KIND, FIELD_LIST_INDENT, FIELD_LIST_MARKER, FIELD_LIST_ORDERED,
    FIELD_TEXT, KIND_CODE_BLOCK, KIND_HEADING, KIND_LIST_ITEM, KIND_PARAGRAPH, KIND_QUOTE,
    OPC_ASSETS_CONTAINER, configure_text_styles, deduplicate_block_order, find_opc_map_key,
    live_block_ids, loro_err, read_main_part, read_opt_map, read_string, read_text,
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
        /// Optional zero-based insertion index among live blocks (defaults to end of document).
        insert_at: Option<usize>,
    },
    /// Deletes a block from the document body.
    DeleteBlock {
        /// Block to remove.
        block_id: BlockId,
    },
    /// Moves a live block to a new zero-based index in document flow order.
    ReorderBlock {
        /// Block to move.
        block_id: BlockId,
        /// Destination zero-based index among live blocks.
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

fn is_text_editable_kind(kind: &str) -> bool {
    matches!(
        kind,
        KIND_PARAGRAPH | KIND_HEADING | KIND_LIST_ITEM | KIND_QUOTE | KIND_CODE_BLOCK
    )
}

fn lookup_editable_block_text(
    doc: &LoroDoc,
    block_id: &BlockId,
) -> Result<(PartPath, LoroText), WordError> {
    let main_part = read_main_part(doc)?;
    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    let entry = read_opt_map(&blocks_map, block_id.as_str())
        .ok_or_else(|| WordError::BlockNotFound(block_id.clone()))?;
    let kind = read_string(&entry, FIELD_KIND)?;
    if !is_text_editable_kind(&kind) {
        return Err(WordError::UnsupportedBlockOperation {
            block_id: block_id.clone(),
            kind,
        });
    }
    let text = read_text(&entry, FIELD_TEXT)?;
    Ok((main_part, text))
}

fn apply_insert_text(
    doc: &LoroDoc,
    block_id: &BlockId,
    char_offset: usize,
    text_to_insert: &str,
) -> Result<Vec<PartPath>, WordError> {
    let (main_part, text) = lookup_editable_block_text(doc, block_id)?;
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
    let (main_part, text) = lookup_editable_block_text(doc, block_id)?;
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
    let (main_part, text) = lookup_editable_block_text(doc, block_id)?;
    let old_len = text.len_unicode();
    if old_len > 0 {
        text.delete(0, old_len).map_err(loro_err)?;
    }
    if !replacement.is_empty() {
        text.insert(0, replacement).map_err(loro_err)?;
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

    let main_part = read_main_part(doc)?;
    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    let entry = read_opt_map(&blocks_map, block_id.as_str())
        .ok_or_else(|| WordError::BlockNotFound(block_id.clone()))?;
    let kind = read_string(&entry, FIELD_KIND)?;
    if !is_text_editable_kind(&kind) {
        return Err(WordError::UnsupportedBlockOperation {
            block_id: block_id.clone(),
            kind,
        });
    }

    for stale_field in [
        FIELD_LIST_ORDERED,
        FIELD_LIST_INDENT,
        FIELD_LIST_MARKER,
        FIELD_CODE_LANGUAGE,
    ] {
        entry.delete(stale_field).map_err(loro_err)?;
    }

    match validated {
        Some(lvl) => {
            entry.insert(FIELD_KIND, KIND_HEADING).map_err(loro_err)?;
            entry
                .insert(FIELD_HEADING_LEVEL, i64::from(lvl.get()))
                .map_err(loro_err)?;
        }
        None => {
            entry.insert(FIELD_KIND, KIND_PARAGRAPH).map_err(loro_err)?;
            entry.delete(FIELD_HEADING_LEVEL).map_err(loro_err)?;
        }
    }

    Ok(vec![main_part])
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

    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    if read_opt_map(&blocks_map, new_block_id.as_str()).is_some() {
        return Err(WordError::DuplicateBlockId(new_block_id.clone()));
    }

    let live_ids = live_block_ids(doc)?;
    let target_live_idx = match insert_at {
        Some(idx) if idx > live_ids.len() => {
            return Err(WordError::BlockIndexOutOfBounds {
                index: idx,
                len: live_ids.len(),
            });
        }
        Some(idx) => idx,
        None => live_ids.len(),
    };

    let entry = blocks_map
        .insert_container(new_block_id.as_str(), LoroMap::new())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_BLOCK_ID, new_block_id.as_str())
        .map_err(loro_err)?;
    match validated_heading {
        Some(lvl) => {
            entry.insert(FIELD_KIND, KIND_HEADING).map_err(loro_err)?;
            entry
                .insert(FIELD_HEADING_LEVEL, i64::from(lvl.get()))
                .map_err(loro_err)?;
        }
        None => {
            entry.insert(FIELD_KIND, KIND_PARAGRAPH).map_err(loro_err)?;
        }
    }
    let text_container = entry
        .insert_container(FIELD_TEXT, LoroText::new())
        .map_err(loro_err)?;
    if !text_content.is_empty() {
        text_container.insert(0, text_content).map_err(loro_err)?;
    }

    let block_order = doc.get_movable_list(BLOCK_ORDER_CONTAINER);
    let raw_insert_idx = raw_insert_index_for_live_pos(&block_order, &live_ids, target_live_idx);
    block_order
        .insert(raw_insert_idx, new_block_id.as_str())
        .map_err(loro_err)?;

    let main_part = read_main_part(doc)?;
    Ok(vec![main_part])
}

fn apply_delete_block(doc: &LoroDoc, block_id: &BlockId) -> Result<Vec<PartPath>, WordError> {
    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    if read_opt_map(&blocks_map, block_id.as_str()).is_none() {
        return Err(WordError::BlockNotFound(block_id.clone()));
    }

    blocks_map.delete(block_id.as_str()).map_err(loro_err)?;

    let block_order = doc.get_movable_list(BLOCK_ORDER_CONTAINER);
    let mut idx = block_order.len();
    while idx > 0 {
        idx -= 1;
        if let Some(ValueOrContainer::Value(LoroValue::String(s))) = block_order.get(idx)
            && s.as_str() == block_id.as_str()
        {
            block_order.delete(idx, 1).map_err(loro_err)?;
        }
    }

    let main_part = read_main_part(doc)?;
    Ok(vec![main_part])
}

fn apply_reorder_block(
    doc: &LoroDoc,
    block_id: &BlockId,
    to_index: usize,
) -> Result<Vec<PartPath>, WordError> {
    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    if read_opt_map(&blocks_map, block_id.as_str()).is_none() {
        return Err(WordError::BlockNotFound(block_id.clone()));
    }

    let live_ids = live_block_ids(doc)?;
    let live_len = live_ids.len();
    if to_index >= live_len {
        return Err(WordError::BlockIndexOutOfBounds {
            index: to_index,
            len: live_len,
        });
    }

    let block_order = doc.get_movable_list(BLOCK_ORDER_CONTAINER);
    deduplicate_block_order(&block_order)?;

    let from_raw = find_raw_index(&block_order, block_id.as_str())
        .ok_or_else(|| WordError::BlockNotFound(block_id.clone()))?;
    let target_block_id = &live_ids[to_index];
    let to_raw = find_raw_index(&block_order, target_block_id.as_str())
        .ok_or_else(|| WordError::BlockNotFound(target_block_id.clone()))?;

    if from_raw != to_raw {
        block_order.mov(from_raw, to_raw).map_err(loro_err)?;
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
    let mut touched = vec![canonical_path];
    if existing_desc.content_type != new_desc.content_type {
        touched.push(PartPath::content_types());
    }
    Ok(touched)
}

fn find_raw_index(order: &LoroMovableList, block_id: &str) -> Option<usize> {
    for idx in 0..order.len() {
        if let Some(ValueOrContainer::Value(LoroValue::String(s))) = order.get(idx)
            && s.as_str() == block_id
        {
            return Some(idx);
        }
    }
    None
}

fn raw_insert_index_for_live_pos(
    order: &LoroMovableList,
    live_ids: &[BlockId],
    live_pos: usize,
) -> usize {
    match live_ids.get(live_pos) {
        Some(next_id) => find_raw_index(order, next_id.as_str()).unwrap_or(order.len()),
        None => order.len(),
    }
}

#[cfg(test)]
mod test;
