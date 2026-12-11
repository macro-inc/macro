//! Loro CRDT schema constants, rich-text mark helpers, canonical hashing, and container accessors.

use std::collections::HashSet;

use loro::{
    Container, ExpandType, LoroDoc, LoroMap, LoroMovableList, LoroText, LoroValue, StyleConfig,
    StyleConfigMap, TextDelta, ValueOrContainer,
};
use opc_core::{PartPath, Relationship, RelationshipTarget, Sha256Hex};

use crate::error::WordError;
use crate::lexical::LexicalTextRun;
use crate::types::{BlockId, HeadingLevel, TextFormatMask};

/// Schema version written into [`META_CONTAINER`].
pub const SCHEMA_VERSION: i64 = 1;

/// Root `LoroMap` holding document-level metadata, `<w:body>` shell, and document XML `RawGuard`.
pub const META_CONTAINER: &str = "wordMeta";

/// Root `LoroMap` holding untouched non-document XML parts (`PartPath` -> `{raw, content_type}`).
pub const OPC_PARTS_CONTAINER: &str = "opcParts";

/// Root `LoroMap` holding `[Content_Types].xml` raw XML passthrough data.
pub const OPC_TYPES_CONTAINER: &str = "opcTypes";

/// Root `LoroMap` holding `.rels` parts (`PartPath` -> `{raw, canonical_hash, entries}`).
pub const OPC_RELS_CONTAINER: &str = "opcRels";

/// Root `LoroMap` holding offloaded binary asset descriptors (`PartPath` -> `AssetDescriptor` JSON).
pub const OPC_ASSETS_CONTAINER: &str = "opcAssets";

/// Root `LoroMovableList` holding ordered [`BlockId`] strings.
pub const BLOCK_ORDER_CONTAINER: &str = "blockOrder";

/// Root `LoroMap` holding per-block metadata, `RawGuard`, and `LoroText` (`BlockId` -> `LoroMap`).
pub const BLOCKS_CONTAINER: &str = "blocks";

// Field names inside `wordMeta`.
pub(crate) const FIELD_SCHEMA_VERSION: &str = "schema_version";
pub(crate) const FIELD_MAIN_PART: &str = "main_part";
pub(crate) const FIELD_DOCUMENT_CONTENT_TYPE: &str = "document_content_type";
pub(crate) const FIELD_DOCUMENT_RAW: &str = "document_raw";
pub(crate) const FIELD_DOCUMENT_CANONICAL_HASH: &str = "document_canonical_hash";
pub(crate) const FIELD_BODY_PREFIX: &str = "body_prefix";
pub(crate) const FIELD_BODY_SUFFIX: &str = "body_suffix";
pub(crate) const FIELD_WML_PREFIX: &str = "wml_prefix";
pub(crate) const FIELD_REL_PREFIX: &str = "rel_prefix";
pub(crate) const FIELD_STRICT_OOXML: &str = "strict_ooxml";

// Shared field names across maps.
pub(crate) const FIELD_RAW: &str = "raw";
pub(crate) const FIELD_CONTENT_TYPE: &str = "content_type";
pub(crate) const FIELD_CANONICAL_HASH: &str = "canonical_hash";
pub(crate) const FIELD_ENTRIES: &str = "entries";

// Field names inside per-block maps (`blocks[block_id]`).
pub(crate) const FIELD_BLOCK_ID: &str = "block_id";
pub(crate) const FIELD_KIND: &str = "kind";
pub(crate) const FIELD_HEADING_LEVEL: &str = "heading_level";
pub(crate) const FIELD_LIST_ORDERED: &str = "list_ordered";
pub(crate) const FIELD_LIST_INDENT: &str = "list_indent";
pub(crate) const FIELD_LIST_MARKER: &str = "list_marker";
pub(crate) const FIELD_CODE_LANGUAGE: &str = "code_language";
pub(crate) const FIELD_TABLE_ROWS: &str = "table_rows";
pub(crate) const FIELD_IMAGE_PART_PATH: &str = "image_part_path";
pub(crate) const FIELD_IMAGE_ALT: &str = "image_alt";
pub(crate) const FIELD_OPAQUE_TAG: &str = "opaque_tag";
pub(crate) const FIELD_TEXT: &str = "text";
pub(crate) const FIELD_RAW_XML: &str = "raw_xml";
pub(crate) const FIELD_P_PR_TEMPLATE: &str = "p_pr_template";
pub(crate) const FIELD_R_PR_TEMPLATE: &str = "r_pr_template";
pub(crate) const FIELD_LEADING_TRIVIA: &str = "leading_trivia";

// Closed set of stored block kind strings.
pub(crate) const KIND_PARAGRAPH: &str = "paragraph";
pub(crate) const KIND_HEADING: &str = "heading";
pub(crate) const KIND_LIST_ITEM: &str = "list_item";
pub(crate) const KIND_QUOTE: &str = "quote";
pub(crate) const KIND_CODE_BLOCK: &str = "code_block";
pub(crate) const KIND_TABLE: &str = "table";
pub(crate) const KIND_HORIZONTAL_RULE: &str = "horizontal_rule";
pub(crate) const KIND_IMAGE: &str = "image";
pub(crate) const KIND_RAW_OPAQUE: &str = "raw_opaque";

// LoroText rich-text mark keys corresponding to Lexical TextFormatMask flags + link.
pub(crate) const MARK_BOLD: &str = "bold";
pub(crate) const MARK_ITALIC: &str = "italic";
pub(crate) const MARK_STRIKETHROUGH: &str = "strikethrough";
pub(crate) const MARK_UNDERLINE: &str = "underline";
pub(crate) const MARK_CODE: &str = "code";
pub(crate) const MARK_SUBSCRIPT: &str = "subscript";
pub(crate) const MARK_SUPERSCRIPT: &str = "superscript";
pub(crate) const MARK_LINK: &str = "link";

/// Configures Loro rich-text style expansion rules for all Lexical format marks on `doc`.
pub(crate) fn configure_text_styles(doc: &LoroDoc) {
    let mut cfg = StyleConfigMap::default_rich_text_config();
    for key in [
        MARK_BOLD,
        MARK_ITALIC,
        MARK_STRIKETHROUGH,
        MARK_UNDERLINE,
        MARK_CODE,
        MARK_SUBSCRIPT,
        MARK_SUPERSCRIPT,
    ] {
        cfg.insert(
            key.into(),
            StyleConfig {
                expand: ExpandType::After,
            },
        );
    }
    cfg.insert(
        MARK_LINK.into(),
        StyleConfig {
            expand: ExpandType::None,
        },
    );
    doc.config_text_style(cfg);
}

/// Maps a Loro error into [`WordError::Loro`].
pub(crate) fn loro_err(err: impl std::fmt::Display) -> WordError {
    WordError::Loro(err.to_string())
}

/// Inserts a length-prefixed UTF-8 slice into `buf` for collision-free canonical hashing.
fn push_len_prefixed(buf: &mut Vec<u8>, s: &str) {
    let len = s.len() as u64;
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
}

/// Structured snapshot of a block's CRDT state used for canonical hashing, export, and projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BlockSnapshot {
    pub block_id: BlockId,
    pub kind: String,
    pub heading_level: Option<HeadingLevel>,
    pub list_ordered: bool,
    pub list_indent: u8,
    pub list_marker: String,
    pub code_language: Option<String>,
    pub table_rows: Vec<Vec<String>>,
    pub image_part_path: Option<PartPath>,
    pub image_alt: String,
    pub opaque_tag: String,
    pub runs: Vec<LexicalTextRun>,
    pub plain_text: String,
}

impl BlockSnapshot {
    /// Computes deterministic, collision-free canonical bytes for `RawGuard` dirty checks.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        push_len_prefixed(&mut buf, &self.kind);
        buf.push(self.heading_level.map_or(0, HeadingLevel::get));
        buf.push(u8::from(self.list_ordered));
        buf.push(self.list_indent);
        push_len_prefixed(&mut buf, &self.list_marker);
        match &self.code_language {
            Some(lang) => {
                buf.push(1);
                push_len_prefixed(&mut buf, lang);
            }
            None => buf.push(0),
        }
        buf.extend_from_slice(&(self.table_rows.len() as u64).to_le_bytes());
        for row in &self.table_rows {
            buf.extend_from_slice(&(row.len() as u64).to_le_bytes());
            for cell in row {
                push_len_prefixed(&mut buf, cell);
            }
        }
        match &self.image_part_path {
            Some(path) => {
                buf.push(1);
                push_len_prefixed(&mut buf, path.as_str());
            }
            None => buf.push(0),
        }
        push_len_prefixed(&mut buf, &self.image_alt);
        push_len_prefixed(&mut buf, &self.opaque_tag);
        buf.extend_from_slice(&(self.runs.len() as u64).to_le_bytes());
        for run in &self.runs {
            push_len_prefixed(&mut buf, &run.text);
            buf.extend_from_slice(&run.format.bits().to_le_bytes());
            match &run.link_url {
                Some(url) => {
                    buf.push(1);
                    push_len_prefixed(&mut buf, url);
                }
                None => buf.push(0),
            }
        }
        buf
    }
}

/// Computes canonical model bytes for the entire ordered block sequence of `document.xml`.
pub(crate) fn canonical_document_bytes(blocks: &[BlockSnapshot]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&(blocks.len() as u64).to_le_bytes());
    for block in blocks {
        push_len_prefixed(&mut buf, block.block_id.as_str());
        let block_bytes = block.canonical_bytes();
        buf.extend_from_slice(&(block_bytes.len() as u64).to_le_bytes());
        buf.extend_from_slice(&block_bytes);
    }
    buf
}

/// Computes canonical model bytes for a `.rels` part (sorted deterministically by [`opc_core::RelId`]).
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

/// Writes `runs` (UTF-8 text + Lexical formatting/link marks) into a fresh [`LoroText`] container.
///
/// Inserts all plain text in pass 1 before applying marks in pass 2 so `ExpandType::After`
/// marks never bleed across subsequent runs during initial population.
pub(crate) fn write_runs_to_loro_text(
    text: &LoroText,
    runs: &[LexicalTextRun],
) -> Result<(), WordError> {
    let total_len: usize = runs.iter().map(|r| r.text.len()).sum();
    if total_len == 0 {
        return Ok(());
    }

    let mut full_text = String::with_capacity(total_len);
    for run in runs {
        full_text.push_str(&run.text);
    }
    text.insert(0, &full_text).map_err(loro_err)?;

    let mut offset_chars: usize = 0;
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        let char_len = run.text.chars().count();
        let end_chars = offset_chars + char_len;
        if !run.format.is_empty() {
            for (flag, key) in [
                (TextFormatMask::BOLD, MARK_BOLD),
                (TextFormatMask::ITALIC, MARK_ITALIC),
                (TextFormatMask::STRIKETHROUGH, MARK_STRIKETHROUGH),
                (TextFormatMask::UNDERLINE, MARK_UNDERLINE),
                (TextFormatMask::CODE, MARK_CODE),
                (TextFormatMask::SUBSCRIPT, MARK_SUBSCRIPT),
                (TextFormatMask::SUPERSCRIPT, MARK_SUPERSCRIPT),
            ] {
                if run.format.contains(flag) {
                    text.mark(offset_chars..end_chars, key, true)
                        .map_err(loro_err)?;
                }
            }
        }
        if let Some(ref url) = run.link_url {
            text.mark(offset_chars..end_chars, MARK_LINK, url.as_str())
                .map_err(loro_err)?;
        }
        offset_chars = end_chars;
    }
    Ok(())
}

/// Reads formatted [`LexicalTextRun`]s from a [`LoroText`] container's delta representation.
pub(crate) fn read_runs_from_loro_text(text: &LoroText) -> Vec<LexicalTextRun> {
    let mut runs: Vec<LexicalTextRun> = Vec::new();
    for delta in text.to_delta() {
        let TextDelta::Insert { insert, attributes } = delta else {
            continue;
        };
        if insert.is_empty() {
            continue;
        }
        let mut mask = TextFormatMask::NONE;
        let mut link_url: Option<String> = None;
        if let Some(attrs) = attributes {
            for (flag, key) in [
                (TextFormatMask::BOLD, MARK_BOLD),
                (TextFormatMask::ITALIC, MARK_ITALIC),
                (TextFormatMask::STRIKETHROUGH, MARK_STRIKETHROUGH),
                (TextFormatMask::UNDERLINE, MARK_UNDERLINE),
                (TextFormatMask::CODE, MARK_CODE),
                (TextFormatMask::SUBSCRIPT, MARK_SUBSCRIPT),
                (TextFormatMask::SUPERSCRIPT, MARK_SUPERSCRIPT),
            ] {
                if matches!(attrs.get(key), Some(LoroValue::Bool(true))) {
                    mask.insert(flag);
                }
            }
            if let Some(LoroValue::String(url)) = attrs.get(MARK_LINK)
                && !url.is_empty()
            {
                link_url = Some(url.to_string());
            }
        }
        if let Some(last) = runs.last_mut()
            && last.format == mask
            && last.link_url == link_url
        {
            last.text.push_str(&insert);
        } else {
            runs.push(LexicalTextRun {
                text: insert,
                format: mask,
                link_url,
            });
        }
    }
    runs
}

/// Reads a complete [`BlockSnapshot`] from a per-block [`LoroMap`].
pub(crate) fn read_block_snapshot(
    block_id: &BlockId,
    entry: &LoroMap,
) -> Result<BlockSnapshot, WordError> {
    let kind = read_string(entry, FIELD_KIND)?;
    let heading_level = match read_opt_i64(entry, FIELD_HEADING_LEVEL) {
        Some(n) => {
            let lvl = u8::try_from(n)
                .map_err(|_| WordError::CorruptState(format!("invalid heading_level {n}")))?;
            Some(HeadingLevel::new(lvl)?)
        }
        None => None,
    };
    let list_ordered = read_opt_bool(entry, FIELD_LIST_ORDERED).unwrap_or(false);
    let list_indent = read_opt_i64(entry, FIELD_LIST_INDENT)
        .and_then(|n| u8::try_from(n).ok())
        .unwrap_or(0);
    let list_marker = read_opt_string(entry, FIELD_LIST_MARKER).unwrap_or_default();
    let code_language = read_opt_string(entry, FIELD_CODE_LANGUAGE);
    let table_rows: Vec<Vec<String>> = match read_opt_string(entry, FIELD_TABLE_ROWS) {
        Some(json) => serde_json::from_str(&json)
            .map_err(|err| WordError::CorruptState(format!("invalid table_rows JSON: {err}")))?,
        None => Vec::new(),
    };
    let image_part_path = match read_opt_string(entry, FIELD_IMAGE_PART_PATH) {
        Some(raw) => Some(PartPath::parse(&raw)?),
        None => None,
    };
    let image_alt = read_opt_string(entry, FIELD_IMAGE_ALT).unwrap_or_default();
    let opaque_tag = read_opt_string(entry, FIELD_OPAQUE_TAG).unwrap_or_default();

    let text_container = read_text(entry, FIELD_TEXT)?;
    let runs = read_runs_from_loro_text(&text_container);
    let plain_text = text_container.to_string();

    Ok(BlockSnapshot {
        block_id: block_id.clone(),
        kind,
        heading_level,
        list_ordered,
        list_indent,
        list_marker,
        code_language,
        table_rows,
        image_part_path,
        image_alt,
        opaque_tag,
        runs,
        plain_text,
    })
}

/// Reads a required UTF-8 string field from `map`.
pub(crate) fn read_string(map: &LoroMap, key: &str) -> Result<String, WordError> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => Ok(s.to_string()),
        _ => Err(WordError::CorruptState(format!(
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

/// Reads an optional `i64` field from `map`.
pub(crate) fn read_opt_i64(map: &LoroMap, key: &str) -> Option<i64> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::I64(n))) => Some(n),
        _ => None,
    }
}

/// Reads an optional `bool` field from `map`.
pub(crate) fn read_opt_bool(map: &LoroMap, key: &str) -> Option<bool> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::Bool(b))) => Some(b),
        _ => None,
    }
}

/// Reads a required nested [`LoroMap`] from `map`.
pub(crate) fn read_map(map: &LoroMap, key: &str) -> Result<LoroMap, WordError> {
    match map.get(key) {
        Some(ValueOrContainer::Container(Container::Map(child))) => Ok(child),
        _ => Err(WordError::CorruptState(format!(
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

/// Reads a required nested [`LoroText`] from `map`.
pub(crate) fn read_text(map: &LoroMap, key: &str) -> Result<LoroText, WordError> {
    match map.get(key) {
        Some(ValueOrContainer::Container(Container::Text(text))) => Ok(text),
        _ => Err(WordError::CorruptState(format!(
            "missing text container `{key}`"
        ))),
    }
}

/// Finds the stored key in `map` matching `target` under case-insensitive OPC part-name rules.
pub(crate) fn find_opc_map_key(map: &LoroMap, target: &PartPath) -> Option<String> {
    let mut keys: Vec<String> = map.keys().map(|k| k.to_string()).collect();
    keys.sort();
    keys.into_iter()
        .find(|k| PartPath::parse(k).is_ok_and(|p| p.eq_opc(target)))
}

/// Returns the ordered list of live [`BlockId`]s (present in both `blockOrder` and `blocks` map),
/// deduplicated deterministically so concurrent deletes or reorders never resurrect removed blocks.
pub(crate) fn live_block_ids(doc: &LoroDoc) -> Result<Vec<BlockId>, WordError> {
    let order = doc.get_movable_list(BLOCK_ORDER_CONTAINER);
    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    let mut seen = HashSet::new();
    let mut result = Vec::with_capacity(order.len());

    for idx in 0..order.len() {
        let Some(ValueOrContainer::Value(LoroValue::String(raw_id))) = order.get(idx) else {
            continue;
        };
        let id_str = raw_id.to_string();
        if read_opt_map(&blocks_map, &id_str).is_none() {
            continue;
        }
        if seen.insert(id_str.clone()) {
            result.push(BlockId::parse(&id_str)?);
        }
    }
    Ok(result)
}

/// Reads the document main part [`PartPath`] from [`META_CONTAINER`].
pub(crate) fn read_main_part(doc: &LoroDoc) -> Result<PartPath, WordError> {
    let meta = doc.get_map(META_CONTAINER);
    let raw = read_string(&meta, FIELD_MAIN_PART)?;
    Ok(PartPath::parse(&raw)?)
}

/// Reads all [`Relationship`] entries from an `opcRels` entry map, sorted by [`opc_core::RelId`].
pub(crate) fn read_rels_entries(rels_entry: &LoroMap) -> Result<Vec<Relationship>, WordError> {
    let entries_map = read_map(rels_entry, FIELD_ENTRIES)?;
    let mut keys: Vec<String> = entries_map.keys().map(|k| k.to_string()).collect();
    keys.sort();

    let mut rels = Vec::with_capacity(keys.len());
    for key in keys {
        let json = read_string(&entries_map, &key)?;
        let rel: Relationship = serde_json::from_str(&json).map_err(|err| {
            WordError::CorruptState(format!("invalid relationship JSON for `{key}`: {err}"))
        })?;
        rels.push(rel);
    }
    Ok(rels)
}

/// Computes a deterministic 64-bit seed from `label` for collision-free [`opc_core::IdSource`].
pub(crate) fn derive_id_seed(label: &str) -> u64 {
    let digest = Sha256Hex::digest(label.as_bytes());
    let first_16 = &digest.as_str()[..16];
    u64::from_str_radix(first_16, 16).expect("16 hex digits always parse as u64")
}

/// Deduplicates duplicate entries in `blockOrder` while preserving first-occurrence order.
pub(crate) fn deduplicate_block_order(order: &LoroMovableList) -> Result<(), WordError> {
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
