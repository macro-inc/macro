//! Canonical `docx_engine::collab` v3 Loro schema constants, RawGuard canonical hashes,
//! and container helpers shared by `word_core` import, export, edit, and projection.

use std::collections::BTreeMap;

use docx_engine::collab::{
    CollabState, FORMAT_VERSION as DOCX_FORMAT_VERSION, KEY_SEPARATOR, container,
};
use docx_engine::document::Shell;
use docx_engine::edit::BlockRecord;
use loro::{ExpandType, LoroDoc, LoroMap, LoroText, LoroValue, StyleConfig, ValueOrContainer};
use opc_core::{OpcError, PartPath, Sha256Hex};

use crate::error::WordError;
use crate::types::BlockId;

/// Canonical Word room format version (`docxMeta.formatVersion == 3`).
pub const SCHEMA_VERSION: u32 = DOCX_FORMAT_VERSION;

/// Root `LoroMap` holding format metadata (`formatVersion`).
pub const META_CONTAINER: &str = container::META;

/// Root `LoroMap` holding XML/text parts (`PartPath -> UTF-8 XML`).
pub const PARTS_CONTAINER: &str = container::PARTS;

/// Root `LoroMap` holding `[Content_Types].xml` entries (`default|ext`, `override|part`).
pub const TYPES_CONTAINER: &str = container::TYPES;

/// Root `LoroMap` holding relationship entries (`relsPart|rId -> <Relationship .../>`).
pub const RELS_CONTAINER: &str = container::RELS;

/// Root `LoroMap` holding block records (`BlockId -> LoroMap { k, p, o, a, x, t }`).
pub const BLOCKS_CONTAINER: &str = container::BLOCKS;

/// Root `LoroMap` holding offloaded binary asset descriptors (`PartPath -> AssetDescriptor` JSON).
pub const OPC_ASSETS_CONTAINER: &str = container::OPC_ASSETS;

/// Root `LoroMap` holding optional lossless `RawGuard` entries for unmodified XML parts
/// (`[Content_Types].xml`, `.rels`, notes parts, and unmodified main document XML).
pub const GUARDS_CONTAINER: &str = "wordGuards";

// Keys inside `wordGuards` entries.
pub(crate) const GUARD_KEY_TYPES: &str = "types";
pub(crate) const GUARD_KEY_MAIN: &str = "main";
pub(crate) const GUARD_PREFIX_RELS: &str = "rels|";
pub(crate) const GUARD_PREFIX_PART: &str = "part|";
pub(crate) const FIELD_RAW: &str = "raw";
pub(crate) const FIELD_HASH: &str = "hash";

/// Configures Loro rich-text expansion rules to match `docx_engine::collab::loro`.
pub(crate) fn configure_text_styles(doc: &LoroDoc) {
    doc.config_default_text_style(Some(StyleConfig {
        expand: ExpandType::None,
    }));
}

/// Returns `true` when `doc` carries the canonical v3 unified `.docx` schema
/// (`docxMeta.formatVersion == 3`, non-empty `wordParts`, and zero legacy `b64:` entries).
pub fn is_unified_v3_word_doc(doc: &LoroDoc) -> bool {
    let Some(version) = docx_engine::collab::loro::format_version(doc) else {
        return false;
    };
    if (version - f64::from(SCHEMA_VERSION)).abs() > f64::EPSILON {
        return false;
    }
    if docx_engine::collab::loro::has_legacy_b64_parts(doc) {
        return false;
    }
    !doc.get_map(PARTS_CONTAINER).is_empty()
}

/// Maps a [`docx_engine::Error`] into [`WordError`], preserving [`opc_core::AssetError`]
/// variants for fault-injection and integrity enforcement.
pub(crate) fn map_docx_error(err: docx_engine::Error) -> WordError {
    match err {
        docx_engine::Error::Asset(asset_err) => WordError::Opc(OpcError::Asset(asset_err)),
        docx_engine::Error::Xml { part, message } => WordError::Xml { part, message },
        other => WordError::CorruptState(other.to_string()),
    }
}

/// Converts a Loro error into [`WordError::Loro`].
pub(crate) fn loro_err(err: impl std::fmt::Display) -> WordError {
    WordError::Loro(err.to_string())
}

/// Resolves the canonical main document [`PartPath`] from `wordParts`.
pub(crate) fn find_main_part(parts: &BTreeMap<String, String>) -> Result<PartPath, WordError> {
    for (name, value) in parts {
        if !name.contains(KEY_SEPARATOR) && value.contains(Shell::BLOCKS) {
            return Ok(PartPath::parse(name)?);
        }
    }
    if parts.contains_key("/word/document.xml") {
        return Ok(PartPath::parse("/word/document.xml")?);
    }
    Err(WordError::CorruptState(
        "missing main document part in wordParts".to_owned(),
    ))
}

/// Returns the sorted top-level blocks (`p == ""`) of `state` in document order `(o, id)`.
pub(crate) fn sorted_top_level_blocks(state: &CollabState) -> Vec<&BlockRecord> {
    let mut top: Vec<&BlockRecord> = state.blocks.iter().filter(|b| b.p.is_empty()).collect();
    top.sort_by(|a, b| a.o.cmp(&b.o).then_with(|| a.id.as_str().cmp(b.id.as_str())));
    top
}

/// Computes the canonical SHA-256 hash of `wordTypes` for `[Content_Types].xml` `RawGuard`.
pub(crate) fn types_canonical_hash(types: &BTreeMap<String, String>) -> Sha256Hex {
    let mut buf = Vec::new();
    for (k, v) in types {
        push_len_prefixed(&mut buf, k.as_bytes());
        push_len_prefixed(&mut buf, v.as_bytes());
    }
    Sha256Hex::digest(&buf)
}

/// Computes the canonical SHA-256 hash of all `wordRels` entries belonging to `rels_part`.
pub(crate) fn rels_canonical_hash(rels: &BTreeMap<String, String>, rels_part: &str) -> Sha256Hex {
    let prefix = format!("{rels_part}{KEY_SEPARATOR}");
    let mut buf = Vec::new();
    for (k, v) in rels {
        if let Some(rid) = k.strip_prefix(&prefix) {
            push_len_prefixed(&mut buf, rid.as_bytes());
            push_len_prefixed(&mut buf, v.as_bytes());
        }
    }
    Sha256Hex::digest(&buf)
}

/// Computes the canonical SHA-256 hash of a split notes part (`part` + all `part|<id>` entries).
pub(crate) fn part_canonical_hash(parts: &BTreeMap<String, String>, part: &str) -> Sha256Hex {
    let prefix = format!("{part}{KEY_SEPARATOR}");
    let mut buf = Vec::new();
    if let Some(skeleton) = parts.get(part) {
        push_len_prefixed(&mut buf, skeleton.as_bytes());
    }
    for (k, v) in parts {
        if let Some(item) = k.strip_prefix(&prefix) {
            push_len_prefixed(&mut buf, item.as_bytes());
            push_len_prefixed(&mut buf, v.as_bytes());
        }
    }
    Sha256Hex::digest(&buf)
}

/// Computes the canonical SHA-256 hash of the main document shell and all `wordBlocks`
/// in deterministic `(parent, order, id)` order.
pub(crate) fn document_canonical_hash(shell: &str, blocks: &[BlockRecord]) -> Sha256Hex {
    let mut sorted: Vec<&BlockRecord> = blocks.iter().collect();
    sorted.sort_by(|a, b| {
        a.p.cmp(&b.p)
            .then_with(|| a.o.cmp(&b.o))
            .then_with(|| a.id.as_str().cmp(b.id.as_str()))
    });
    let mut buf = Vec::new();
    push_len_prefixed(&mut buf, shell.as_bytes());
    for block in sorted {
        push_len_prefixed(&mut buf, block.id.as_str().as_bytes());
        push_len_prefixed(&mut buf, block.k.as_bytes());
        push_len_prefixed(&mut buf, block.p.as_bytes());
        push_len_prefixed(&mut buf, block.o.as_bytes());
        push_len_prefixed(&mut buf, block.a.as_bytes());
        push_len_prefixed(&mut buf, block.x.as_bytes());
        if let Some(delta) = &block.t {
            let json = serde_json::to_string(delta).unwrap_or_default();
            push_len_prefixed(&mut buf, json.as_bytes());
        } else {
            push_len_prefixed(&mut buf, b"");
        }
    }
    Sha256Hex::digest(&buf)
}

fn push_len_prefixed(buf: &mut Vec<u8>, bytes: &[u8]) {
    buf.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    buf.extend_from_slice(bytes);
}

/// Looks up a key in `map` matching `target` case-insensitively per ECMA-376 OPC rules.
pub(crate) fn find_opc_map_key(map: &LoroMap, target: &PartPath) -> Option<String> {
    if map.get(target.as_str()).is_some() {
        return Some(target.as_str().to_owned());
    }
    let needle = target.opc_key();
    let mut keys: Vec<String> = map.keys().map(|k| k.to_string()).collect();
    keys.sort();
    keys.into_iter().find(|k| {
        PartPath::parse(k)
            .map(|p| p.opc_key() == needle)
            .unwrap_or(false)
    })
}

/// Reads an optional nested [`LoroMap`] at `key`.
pub(crate) fn read_opt_map(map: &LoroMap, key: &str) -> Option<LoroMap> {
    match map.get(key) {
        Some(ValueOrContainer::Container(c)) => c.into_map().ok(),
        _ => None,
    }
}

/// Reads a required UTF-8 string value at `key`.
pub(crate) fn read_string(map: &LoroMap, key: &str) -> Result<String, WordError> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => Ok(s.to_string()),
        _ => Err(WordError::CorruptState(format!(
            "expected string value at key `{key}`"
        ))),
    }
}

/// Reads an optional UTF-8 string value at `key`.
pub(crate) fn read_opt_string(map: &LoroMap, key: &str) -> Option<String> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => Some(s.to_string()),
        _ => None,
    }
}

/// Reads a nested [`LoroText`] container at `key`.
pub(crate) fn read_text(map: &LoroMap, key: &str) -> Result<LoroText, WordError> {
    match map.get(key) {
        Some(ValueOrContainer::Container(c)) => c
            .into_text()
            .map_err(|_| WordError::CorruptState(format!("expected LoroText at key `{key}`"))),
        _ => Err(WordError::CorruptState(format!(
            "missing LoroText at key `{key}`"
        ))),
    }
}

/// Parses a validated [`BlockId`] from a `docx_engine` block id string.
pub(crate) fn parse_block_id(raw: &str) -> Result<BlockId, WordError> {
    Ok(BlockId::parse(raw)?)
}
