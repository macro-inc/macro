//! The containers of [`crate::collab`] as a Loro document, read and written
//! exactly as the web editor does (`apps/web/src/features/block-write/core/docx-loro.ts`:
//! `writeCollabState`, `readCollabState`, `readV1State`). The server seeds
//! documents nobody has opened with [`write_state`] and reads the live
//! document back with [`shared_state`].

use super::{BlockRecord, CollabState, FORMAT_VERSION, V1State, container};
use crate::document::Document;
use crate::error::{Error, Result};
use crate::model::block::BlockId;
use crate::model::content::DeltaOp;
use ::loro::{
    ExpandType, LoroDoc, LoroMap, LoroText, LoroValue, StyleConfig, TextDelta, ValueOrContainer,
};
use opc_core::{AssetDescriptor, PartPath};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Containers of the first format.
mod legacy {
    pub const BLOCKS: &str = "docxBlocks";
    pub const ORDER: &str = "docxOrder";
    pub const PARTS: &str = "docxParts";
}

fn collab_error(error: impl std::fmt::Display) -> Error {
    Error::Collab(error.to_string())
}

/// Writes a document's whole state, as a seed, in one commit.
pub fn write_state(doc: &LoroDoc, state: &CollabState) -> Result<()> {
    write_state_with_assets(doc, state)
}

/// Writes a document's whole v3 state (including `opcAssets` descriptors) in one commit.
pub fn write_state_with_assets(doc: &LoroDoc, state: &CollabState) -> Result<()> {
    // A mark never grows over text typed next to it: the engine states the
    // full formatting of every insertion.
    doc.config_default_text_style(Some(StyleConfig {
        expand: ExpandType::None,
    }));
    for (name, entries) in [
        (container::PARTS, &state.parts),
        (container::TYPES, &state.types),
        (container::RELS, &state.rels),
    ] {
        let map = doc.get_map(name);
        for (key, value) in entries {
            map.insert(key, value.as_str()).map_err(collab_error)?;
        }
    }
    let assets_map = doc.get_map(container::OPC_ASSETS);
    for (part_path, descriptor) in &state.assets {
        let canonical = PartPath::parse(part_path).map_err(collab_error)?;
        let json = serde_json::to_string(descriptor).map_err(collab_error)?;
        assets_map
            .insert(canonical.as_str(), json.as_str())
            .map_err(collab_error)?;
    }
    let blocks = doc.get_map(container::BLOCKS);
    for record in &state.blocks {
        write_block(&blocks, record).map_err(collab_error)?;
    }
    // JavaScript numbers are doubles; store the version the way the editor does.
    doc.get_map(container::META)
        .insert("formatVersion", f64::from(FORMAT_VERSION))
        .map_err(collab_error)?;
    doc.commit();
    Ok(())
}

/// Removes all entries from the legacy v1 containers (`docxBlocks`, `docxOrder`, `docxParts`).
pub fn clear_v1_containers(doc: &LoroDoc) -> Result<()> {
    for name in [legacy::BLOCKS, legacy::ORDER, legacy::PARTS] {
        let map = doc.get_map(name);
        let keys: Vec<String> = map.keys().map(|k| k.to_string()).collect();
        for key in keys {
            map.delete(&key).map_err(collab_error)?;
        }
    }
    Ok(())
}

/// Returns `true` when `wordParts` still holds any legacy inline `b64:` binary entries.
pub fn has_legacy_b64_parts(doc: &LoroDoc) -> bool {
    let mut found = false;
    doc.get_map(container::PARTS).for_each(|_, value| {
        if let ValueOrContainer::Value(LoroValue::String(text)) = value
            && text.starts_with("b64:")
        {
            found = true;
        }
    });
    found
}

fn write_block(blocks: &LoroMap, record: &BlockRecord) -> ::loro::LoroResult<()> {
    let block = blocks.insert_container(record.id.as_str(), LoroMap::new())?;
    block.insert("k", record.k.as_str())?;
    block.insert("p", record.p.as_str())?;
    block.insert("o", record.o.as_str())?;
    block.insert("a", record.a.as_str())?;
    block.insert("x", record.x.as_str())?;
    if let Some(delta) = &record.t {
        let text = block.insert_container("t", LoroText::new())?;
        if !delta.is_empty() {
            text.apply_delta(&delta.iter().map(text_delta).collect::<Vec<_>>())?;
        }
    }
    Ok(())
}

fn text_delta(op: &DeltaOp) -> TextDelta {
    let marks = |attributes: &BTreeMap<String, serde_json::Value>| {
        (!attributes.is_empty()).then(|| {
            attributes
                .iter()
                .map(|(key, value)| (key.clone(), loro_value(value)))
                .collect()
        })
    };
    match op {
        DeltaOp::Insert { insert, attributes } => TextDelta::Insert {
            insert: insert.clone(),
            attributes: marks(attributes),
        },
        DeltaOp::Delete { delete } => TextDelta::Delete { delete: *delete },
        DeltaOp::Retain { retain, attributes } => TextDelta::Retain {
            retain: *retain,
            attributes: marks(attributes),
        },
    }
}

/// A JSON value as the web editor's Loro bindings store it.
fn loro_value(value: &serde_json::Value) -> LoroValue {
    match value {
        serde_json::Value::Null => LoroValue::Null,
        serde_json::Value::Bool(flag) => LoroValue::Bool(*flag),
        serde_json::Value::Number(number) => {
            number.as_f64().map_or(LoroValue::Null, LoroValue::Double)
        }
        serde_json::Value::String(text) => LoroValue::from(text.as_str()),
        serde_json::Value::Array(items) => {
            LoroValue::from(items.iter().map(loro_value).collect::<Vec<_>>())
        }
        serde_json::Value::Object(fields) => LoroValue::from(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), loro_value(value)))
                .collect::<HashMap<_, _>>(),
        ),
    }
}

/// `docxMeta.formatVersion`, or `None` while nobody has seeded the document.
pub fn format_version(doc: &LoroDoc) -> Option<f64> {
    match doc.get_map(container::META).get("formatVersion")? {
        ValueOrContainer::Value(LoroValue::Double(version)) => Some(version),
        ValueOrContainer::Value(LoroValue::I64(version)) => Some(version as f64),
        _ => None,
    }
}

/// The string entries of a flat map; other values are not entries.
fn string_entries(map: &LoroMap) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    map.for_each(|key, value| {
        if let ValueOrContainer::Value(LoroValue::String(text)) = value {
            out.insert(key.to_owned(), text.to_string());
        }
    });
    out
}

fn field(map: &LoroMap, key: &str) -> String {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(text))) => text.to_string(),
        _ => String::new(),
    }
}

/// Marks as the engine's delta attributes.
fn attributes(
    marks: Option<impl IntoIterator<Item = (String, LoroValue)>>,
) -> BTreeMap<String, serde_json::Value> {
    marks
        .into_iter()
        .flatten()
        .map(|(key, value)| {
            let value = serde_json::to_value(&value).unwrap_or(serde_json::Value::Null);
            (key, value)
        })
        .collect()
}

/// A text delta as the engine reads it.
fn delta_op(op: TextDelta) -> DeltaOp {
    match op {
        TextDelta::Insert {
            insert,
            attributes: marks,
        } => DeltaOp::Insert {
            insert,
            attributes: attributes(marks),
        },
        TextDelta::Retain {
            retain,
            attributes: marks,
        } => DeltaOp::Retain {
            retain,
            attributes: attributes(marks),
        },
        TextDelta::Delete { delete } => DeltaOp::Delete { delete },
    }
}

/// One block as stored, or `None` when the entry is not a block.
fn read_block(id: &str, value: ValueOrContainer) -> Option<BlockRecord> {
    let ValueOrContainer::Container(block) = value else {
        return None;
    };
    let block = block.into_map().ok()?;
    let k = field(&block, "k");
    if k.is_empty() {
        return None;
    }
    let t = match block.get("t") {
        Some(ValueOrContainer::Container(text)) => text
            .into_text()
            .ok()
            .map(|text| text.to_delta().into_iter().map(delta_op).collect()),
        _ => None,
    };
    let t = match t {
        None if k == "p" => Some(Vec::new()),
        t => t,
    };
    Some(BlockRecord {
        id: BlockId::new(id),
        p: field(&block, "p"),
        o: field(&block, "o"),
        a: field(&block, "a"),
        x: field(&block, "x"),
        t,
        k,
    })
}

/// The whole shared state in the current format. Blocks come parents
/// first, so a table's rows find it.
pub fn read_state(doc: &LoroDoc) -> CollabState {
    read_state_with_assets(doc).unwrap_or_else(|_| read_state_without_assets(doc))
}

fn read_state_without_assets(doc: &LoroDoc) -> CollabState {
    let mut blocks = Vec::new();
    doc.get_map(container::BLOCKS).for_each(|id, value| {
        if let Some(record) = read_block(id, value) {
            blocks.push(record);
        }
    });
    blocks.sort_by(|a, b| a.id.cmp(&b.id));
    let parents: HashMap<String, String> = blocks
        .iter()
        .map(|block| (block.id.as_str().to_owned(), block.p.clone()))
        .collect();
    // How many of its ancestors the room holds, however deep; a cycle left
    // by concurrent moves is walked once.
    let depth = |block: &BlockRecord| {
        let mut ancestors = HashSet::new();
        let mut parent = block.p.as_str();
        while let Some(grandparent) = parents.get(parent) {
            if !ancestors.insert(parent) {
                break;
            }
            parent = grandparent.as_str();
        }
        ancestors.len()
    };
    blocks.sort_by_cached_key(depth);
    CollabState {
        parts: string_entries(&doc.get_map(container::PARTS)),
        types: string_entries(&doc.get_map(container::TYPES)),
        rels: string_entries(&doc.get_map(container::RELS)),
        blocks,
        assets: BTreeMap::new(),
    }
}

/// Reads the full v3 shared state including validated `opcAssets` descriptors (failing closed on
/// corrupt `opcAssets` keys or descriptor JSON).
pub fn read_state_with_assets(doc: &LoroDoc) -> Result<CollabState> {
    let mut state = read_state_without_assets(doc);
    let assets_map = doc.get_map(container::OPC_ASSETS);
    let mut keys: Vec<String> = assets_map.keys().map(|k| k.to_string()).collect();
    keys.sort();
    for key in keys {
        let path = PartPath::parse(&key).map_err(|err| {
            Error::Collab(format!(
                "invalid OPC part path `{key}` in `{}`: {err}",
                container::OPC_ASSETS
            ))
        })?;
        let raw_json = match assets_map.get(&key) {
            Some(ValueOrContainer::Value(LoroValue::String(text))) => text.to_string(),
            _ => {
                return Err(Error::Collab(format!(
                    "expected JSON descriptor string for `{key}` in `{}`",
                    container::OPC_ASSETS
                )));
            }
        };
        let descriptor: AssetDescriptor = serde_json::from_str(&raw_json).map_err(|err| {
            Error::Collab(format!(
                "invalid asset descriptor JSON for `{key}` in `{}`: {err}",
                container::OPC_ASSETS
            ))
        })?;
        state.assets.insert(path.as_str().to_owned(), descriptor);
    }
    Ok(state)
}

/// The first format's state, blocks in their shared order.
pub fn read_v1_state(doc: &LoroDoc) -> V1State {
    let blocks = string_entries(&doc.get_map(legacy::BLOCKS));
    let mut keys: Vec<(String, String)> = string_entries(&doc.get_map(legacy::ORDER))
        .into_iter()
        .filter(|(id, _)| blocks.contains_key(id))
        .collect();
    keys.sort_by(|(id_a, key_a), (id_b, key_b)| key_a.cmp(key_b).then(id_a.cmp(id_b)));
    V1State {
        order: keys.into_iter().map(|(id, _)| id).collect(),
        blocks,
        parts: string_entries(&doc.get_map(legacy::PARTS)),
    }
}

/// The document a room holds, in the current format whichever format it
/// was written in, or `None` while nobody has seeded it. A first-format
/// room is read as an editor opening it migrates it.
pub fn shared_state(doc: &LoroDoc) -> Result<Option<CollabState>> {
    let Some(version) = format_version(doc) else {
        return Ok(None);
    };
    if version < 2.0 {
        return Document::from_v1(&read_v1_state(doc))?
            .collab_state()
            .map(Some);
    }
    read_state_with_assets(doc).map(Some)
}

#[cfg(test)]
mod test;
