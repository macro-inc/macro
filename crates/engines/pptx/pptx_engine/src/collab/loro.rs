//! The maps of [`crate::collab`] as a Loro document, read and written exactly
//! as the web editor does (`apps/web/src/features/block-pptx/core/collab-entries.ts`):
//! one root map of strings per container, and in `pptxText` one map per
//! shared text (`raw`, `hash`, `tag`, `head`, and the rich text `t`).
//!
//! The server reads a live room with [`read_entries`] and writes what an
//! engine reports with [`write_changes`]; it commits.

use super::text_body::{self, DeltaOp};
use super::{
    CollabChange, Entries, FORMAT_VERSION, TextChange, TextEdit, TextEntry, TextEntryWire,
};
use super::{assets, container};
use crate::error::{Error, Result};
use ::loro::{
    ExpandType, LoroDoc, LoroMap, LoroText, LoroValue, StyleConfig, TextDelta, ValueOrContainer,
};
use std::collections::BTreeMap;

/// The rich text of a shared text's map.
const TEXT_KEY: &str = "t";

fn loro_error(error: impl std::fmt::Display) -> Error {
    Error::InvalidEdit(format!("shared presentation: {error}"))
}

/// `pptxMeta.format`, or `None` while nobody has seeded the room. A value
/// that is not a whole number reads as newer than any format.
pub fn format(doc: &LoroDoc) -> Option<u32> {
    match doc.get_map(container::META).get("format")? {
        ValueOrContainer::Value(LoroValue::String(text)) => {
            Some(text.trim().parse().unwrap_or(u32::MAX))
        }
        ValueOrContainer::Value(LoroValue::I64(value)) => {
            Some(u32::try_from(value).unwrap_or(u32::MAX))
        }
        ValueOrContainer::Value(LoroValue::Double(value))
            if value.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&value) =>
        {
            Some(value as u32)
        }
        _ => Some(u32::MAX),
    }
}

/// Whether `pptxParts` still holds a binary part inline (base64, as
/// formats 1 and 2 kept them).
pub fn has_inline_binaries(doc: &LoroDoc) -> bool {
    let mut found = false;
    doc.get_map(container::PARTS).for_each(|_, value| {
        if let ValueOrContainer::Value(LoroValue::String(text)) = value
            && text.starts_with(assets::PENDING_ASSET_PREFIX)
        {
            found = true;
        }
    });
    found
}

/// Whether the room holds a presentation in the current format: format 3,
/// parts present, and no binary part inline.
pub fn is_current(doc: &LoroDoc) -> bool {
    format(doc) == Some(FORMAT_VERSION)
        && !doc.get_map(container::PARTS).is_empty()
        && !has_inline_binaries(doc)
}

/// The string entries of a root map; other values are not entries.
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

/// One shared text as stored, or `None` when the value is not one.
fn read_text(value: ValueOrContainer) -> Option<TextEntry> {
    let ValueOrContainer::Container(map) = value else {
        return None;
    };
    let map = map.into_map().ok()?;
    let text = match map.get(TEXT_KEY) {
        Some(ValueOrContainer::Container(text)) => text
            .into_text()
            .ok()
            .map(|text| text.to_delta().into_iter().filter_map(insert_op).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    TextEntry::try_from(TextEntryWire {
        raw: field(&map, "raw"),
        hash: field(&map, "hash"),
        tag: field(&map, "tag"),
        head: field(&map, "head"),
        text,
    })
    .ok()
}

/// An insert of a rich text's content as the engine reads it (string marks).
fn insert_op(op: TextDelta) -> Option<DeltaOp> {
    let TextDelta::Insert { insert, attributes } = op else {
        return None;
    };
    let attributes = attributes
        .into_iter()
        .flatten()
        .filter_map(|(key, value)| match value {
            LoroValue::String(text) => Some((key, text.to_string())),
            _ => None,
        })
        .collect();
    Some(DeltaOp::Insert { insert, attributes })
}

/// Every entry of the room, shared texts included.
pub fn read_entries(doc: &LoroDoc) -> Result<Entries> {
    let mut entries = Entries::default();
    for name in container::ALL {
        let values = string_entries(&doc.get_map(name));
        if !values.is_empty() {
            entries.maps.insert(name.to_owned(), values);
        }
    }
    doc.get_map(container::TEXT).for_each(|key, value| {
        if let Some(entry) = read_text(value) {
            entries.texts.insert(key.to_owned(), entry);
        }
    });
    entries.check_format()?;
    Ok(entries)
}

/// An engine delta as a Loro one (counts in characters, as the Rust
/// bindings count).
fn loro_delta(op: &DeltaOp) -> TextDelta {
    match op {
        DeltaOp::Insert { insert, attributes } => TextDelta::Insert {
            insert: insert.clone(),
            attributes: (!attributes.is_empty()).then(|| {
                attributes
                    .iter()
                    .map(|(key, value)| (key.clone(), LoroValue::from(value.as_str())))
                    .collect()
            }),
        },
        DeltaOp::Retain { retain, attributes } => TextDelta::Retain {
            retain: *retain,
            attributes: (!attributes.is_empty()).then(|| {
                attributes
                    .iter()
                    .map(|(key, value)| {
                        let value = value.as_deref().map_or(LoroValue::Null, LoroValue::from);
                        (key.clone(), value)
                    })
                    .collect()
            }),
        },
        DeltaOp::Delete { delete } => TextDelta::Delete { delete: *delete },
    }
}

fn write_text(texts: &LoroMap, key: &str, entry: &TextEntry) -> ::loro::LoroResult<()> {
    let map = texts.insert_container(key, LoroMap::new())?;
    map.insert("raw", entry.raw.as_str())?;
    map.insert("hash", entry.hash.as_str())?;
    map.insert("tag", entry.body.tag.as_str())?;
    map.insert("head", entry.body.head.as_str())?;
    let text = map.insert_container(TEXT_KEY, LoroText::new())?;
    let delta: Vec<TextDelta> = entry.body.to_delta().iter().map(loro_delta).collect();
    if !delta.is_empty() {
        text.apply_delta(&delta)?;
    }
    Ok(())
}

fn write_text_change(texts: &LoroMap, change: &TextChange) -> Result<()> {
    match &change.edit {
        TextEdit::Delete => texts.delete(&change.text).map_err(loro_error),
        TextEdit::Set { entry } => write_text(texts, &change.text, entry).map_err(loro_error),
        TextEdit::Update { head, delta } => {
            // A text another peer removed (with its shape) takes no edits.
            let Some(value) = texts.get(&change.text) else {
                return Ok(());
            };
            let Some(current) = read_text(value.clone()) else {
                return Ok(());
            };
            let ValueOrContainer::Container(map) = value else {
                return Ok(());
            };
            let map = map
                .into_map()
                .map_err(|_| loro_error("a shared text is not a map"))?;
            if let Some(head) = head {
                map.insert("head", head.as_str()).map_err(loro_error)?;
            }
            if delta.is_empty() {
                return Ok(());
            }
            // The engine counts UTF-16 units (as the web editor's Loro does).
            let delta = text_body::from_utf16(&current.body.chars, delta).ok_or_else(|| {
                loro_error(format!(
                    "the update doesn't fit shared text {}",
                    change.text
                ))
            })?;
            let text = match map.get(TEXT_KEY) {
                Some(ValueOrContainer::Container(text)) => text
                    .into_text()
                    .map_err(|_| loro_error("a shared text's content is not a text"))?,
                _ => map
                    .insert_container(TEXT_KEY, LoroText::new())
                    .map_err(loro_error)?,
            };
            let delta: Vec<TextDelta> = delta.iter().map(loro_delta).collect();
            text.apply_delta(&delta).map_err(loro_error)
        }
    }
}

/// Writes `changes` (as [`super::Presentation::collab_changes`] reports
/// them, pending assets already stored by [`assets::offload`]) to the room.
/// The caller commits. A pending asset is refused: nothing binary is ever
/// written to the room.
pub fn write_changes(doc: &LoroDoc, changes: &[CollabChange]) -> Result<()> {
    // A mark never grows over text typed next to it: the engine states the
    // full formatting of every insertion.
    doc.config_default_text_style(Some(StyleConfig {
        expand: ExpandType::None,
    }));
    let texts = doc.get_map(container::TEXT);
    for change in changes {
        match change {
            CollabChange::Text(change) => write_text_change(&texts, change)?,
            CollabChange::Entry(entry) => {
                if !container::ALL.contains(&entry.container.as_str()) {
                    continue;
                }
                let map = doc.get_map(entry.container.as_str());
                match &entry.value {
                    None => map.delete(&entry.key).map_err(loro_error)?,
                    Some(value)
                        if entry.container == container::OPC_ASSETS
                            && assets::is_pending(value) =>
                    {
                        return Err(loro_error(format!(
                            "`{}` was not stored before writing",
                            entry.key
                        )));
                    }
                    Some(value) => map.insert(&entry.key, value.as_str()).map_err(loro_error)?,
                }
            }
        }
    }
    Ok(())
}

/// Writes whole `entries` (a freshly imported presentation, say) to an empty room. The caller
/// commits. Like [`write_changes`], it refuses a pending asset.
pub fn write_entries(doc: &LoroDoc, entries: &Entries) -> Result<()> {
    let maps = entries.maps.iter().flat_map(|(name, map)| {
        map.iter().map(|(key, value)| {
            CollabChange::from(super::EntryChange {
                container: name.clone(),
                key: key.clone(),
                value: Some(value.clone()),
            })
        })
    });
    let texts = entries.texts.iter().map(|(key, entry)| {
        CollabChange::from(TextChange {
            text: key.clone(),
            edit: TextEdit::Set {
                entry: entry.clone(),
            },
        })
    });
    write_changes(doc, &maps.chain(texts).collect::<Vec<_>>())
}

#[cfg(test)]
mod test;
