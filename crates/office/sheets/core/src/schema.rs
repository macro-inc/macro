//! Loro CRDT schema constants, canonical hashing helpers, and typed container accessors.

use std::collections::{BTreeMap, HashSet};

use loro::{Container, LoroDoc, LoroMap, LoroValue, ValueOrContainer};
use opc_core::{PartPath, RelId, Relationship, RelationshipTarget, Sha256Hex};
use serde::{Deserialize, Serialize};

use crate::error::SheetsError;
use crate::types::{CachedValue, CellRef, CellValue, MAX_SHEET_NAME_CHARS, SheetId, SheetName};

/// Schema version written into [`META_CONTAINER`].
pub const SCHEMA_VERSION: i64 = 1;

/// Root `LoroMap` holding workbook-level metadata and `workbook.xml` `RawGuard`.
pub const META_CONTAINER: &str = "sheetsMeta";

/// Root `LoroMap` holding untouched non-sheet XML parts (`PartPath` -> `{raw, content_type}`).
pub const OPC_PARTS_CONTAINER: &str = "opcParts";

/// Root `LoroMap` holding `[Content_Types].xml` raw XML passthrough data.
pub const OPC_TYPES_CONTAINER: &str = "opcTypes";

/// Root `LoroMap` holding `.rels` parts (`PartPath` -> `{raw, canonical_hash, entries}`).
pub const OPC_RELS_CONTAINER: &str = "opcRels";

/// Root `LoroMap` holding offloaded binary asset descriptors (`PartPath` -> `AssetDescriptor` JSON).
pub const OPC_ASSETS_CONTAINER: &str = "opcAssets";

/// Root `LoroMovableList` holding ordered [`SheetId`] strings.
pub const SHEET_ORDER_CONTAINER: &str = "sheetOrder";

/// Root `LoroMap` holding per-sheet metadata and worksheet-level `RawGuard` (`SheetId` -> `LoroMap`).
pub const SHEETS_CONTAINER: &str = "sheets";

/// Root `LoroMap` holding per-sheet cell maps (`SheetId` -> `LoroMap(CellRef -> StoredCell JSON)`).
pub const CELLS_CONTAINER: &str = "cells";

// Field names inside `sheetsMeta`.
pub(crate) const FIELD_SCHEMA_VERSION: &str = "schema_version";
pub(crate) const FIELD_MAIN_PART: &str = "main_part";
pub(crate) const FIELD_WORKBOOK_CONTENT_TYPE: &str = "workbook_content_type";
pub(crate) const FIELD_WORKBOOK_RAW: &str = "workbook_raw";
pub(crate) const FIELD_WORKBOOK_SHEETS_HASH: &str = "workbook_sheets_hash";
pub(crate) const FIELD_STRICT_OOXML: &str = "strict_ooxml";
pub(crate) const FIELD_FORMULAS_DIRTY: &str = "formulas_dirty";

// Shared field names across maps.
pub(crate) const FIELD_RAW: &str = "raw";
pub(crate) const FIELD_CONTENT_TYPE: &str = "content_type";
pub(crate) const FIELD_CANONICAL_HASH: &str = "canonical_hash";
pub(crate) const FIELD_ENTRIES: &str = "entries";

// Field names inside per-sheet maps (`sheets[sheet_id]`).
pub(crate) const FIELD_SHEET_ID: &str = "sheet_id";
pub(crate) const FIELD_OOXML_ID: &str = "ooxml_id";
pub(crate) const FIELD_NAME: &str = "name";
pub(crate) const FIELD_REL_ID: &str = "rel_id";
pub(crate) const FIELD_PART_PATH: &str = "part_path";
pub(crate) const FIELD_STATE: &str = "state";
pub(crate) const FIELD_IS_WORKSHEET: &str = "is_worksheet";
pub(crate) const FIELD_RAW_XML: &str = "raw_xml";

/// Compact cell record stored per `CellRef` key inside `cells[sheet_id]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct StoredCell {
    /// Typed cell value or formula.
    pub value: CellValue,
    /// Preserved OOXML `s="..."` style index attribute, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_idx: Option<u32>,
}

/// Canonical descriptor for one `<sheet>` entry in `workbook.xml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorkbookSheetEntry {
    pub ooxml_id: u32,
    pub name: SheetName,
    pub state: Option<String>,
    pub rel_id: RelId,
}

/// Maps a Loro error into [`SheetsError::Loro`].
pub(crate) fn loro_err(err: impl std::fmt::Display) -> SheetsError {
    SheetsError::Loro(err.to_string())
}

/// Inserts a length-prefixed UTF-8 slice into `buf` for collision-free canonical hashing.
fn push_len_prefixed(buf: &mut Vec<u8>, s: &str) {
    let len = s.len() as u64;
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
}

fn push_f64(buf: &mut Vec<u8>, n: f64) {
    let clean = if n == 0.0 { 0.0 } else { n };
    buf.extend_from_slice(&clean.to_bits().to_le_bytes());
}

fn push_cached_value(buf: &mut Vec<u8>, cached: &CachedValue) {
    match cached {
        CachedValue::Number(n) => {
            buf.push(1);
            push_f64(buf, *n);
        }
        CachedValue::Text(s) => {
            buf.push(2);
            push_len_prefixed(buf, s);
        }
        CachedValue::Bool(b) => {
            buf.push(3);
            buf.push(u8::from(*b));
        }
        CachedValue::Error(e) => {
            buf.push(4);
            push_len_prefixed(buf, e);
        }
    }
}

fn push_cell_value(buf: &mut Vec<u8>, value: &CellValue) {
    match value {
        CellValue::Empty => buf.push(0),
        CellValue::Number(n) => {
            buf.push(1);
            push_f64(buf, *n);
        }
        CellValue::Text(s) => {
            buf.push(2);
            push_len_prefixed(buf, s);
        }
        CellValue::Bool(b) => {
            buf.push(3);
            buf.push(u8::from(*b));
        }
        CellValue::Error(e) => {
            buf.push(4);
            push_len_prefixed(buf, e);
        }
        CellValue::Formula { expression, cached } => {
            buf.push(5);
            push_len_prefixed(buf, expression);
            match cached {
                None => buf.push(0),
                Some(c) => {
                    buf.push(1);
                    push_cached_value(buf, c);
                }
            }
        }
    }
}

/// Computes canonical model bytes for a worksheet's sorted cell map (ignoring empty cells).
pub(crate) fn canonical_sheet_cells_bytes(cells: &BTreeMap<CellRef, StoredCell>) -> Vec<u8> {
    let non_empty: Vec<(&CellRef, &StoredCell)> = cells
        .iter()
        .filter(|(_, cell)| !cell.value.is_empty())
        .collect();
    let mut buf = Vec::with_capacity(non_empty.len() * 24 + 8);
    buf.extend_from_slice(&(non_empty.len() as u64).to_le_bytes());
    for (cell_ref, cell) in non_empty {
        buf.extend_from_slice(&cell_ref.row().to_le_bytes());
        buf.extend_from_slice(&cell_ref.col().to_le_bytes());
        match cell.style_idx {
            None => buf.push(0),
            Some(s) => {
                buf.push(1);
                buf.extend_from_slice(&s.to_le_bytes());
            }
        }
        push_cell_value(&mut buf, &cell.value);
    }
    buf
}

/// Computes canonical model bytes for `workbook.xml`'s ordered `<sheets>` entries.
pub(crate) fn canonical_workbook_sheets_bytes(entries: &[WorkbookSheetEntry]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(entries.len() * 48 + 8);
    buf.extend_from_slice(&(entries.len() as u64).to_le_bytes());
    for entry in entries {
        buf.extend_from_slice(&entry.ooxml_id.to_le_bytes());
        push_len_prefixed(&mut buf, entry.name.as_str());
        match entry.state.as_deref() {
            None | Some("") => buf.push(0),
            Some(state) => {
                buf.push(1);
                push_len_prefixed(&mut buf, state);
            }
        }
        push_len_prefixed(&mut buf, entry.rel_id.as_str());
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
pub(crate) fn read_string(map: &LoroMap, key: &str) -> Result<String, SheetsError> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => Ok(s.to_string()),
        _ => Err(SheetsError::CorruptState(format!(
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
pub(crate) fn read_i64(map: &LoroMap, key: &str) -> Result<i64, SheetsError> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::I64(n))) => Ok(n),
        _ => Err(SheetsError::CorruptState(format!(
            "missing i64 field `{key}`"
        ))),
    }
}

/// Reads a boolean field from `map`, defaulting to `default` when absent.
pub(crate) fn read_bool_or(map: &LoroMap, key: &str, default: bool) -> bool {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::Bool(b))) => b,
        _ => default,
    }
}

/// Reads a required nested [`LoroMap`] from `map`.
pub(crate) fn read_map(map: &LoroMap, key: &str) -> Result<LoroMap, SheetsError> {
    match map.get(key) {
        Some(ValueOrContainer::Container(Container::Map(child))) => Ok(child),
        _ => Err(SheetsError::CorruptState(format!(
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

/// Returns the ordered list of live [`SheetId`]s (present in both `sheetOrder` and `sheets`),
/// deduplicated deterministically so concurrent deletes or reorders never resurrect removed sheets.
pub(crate) fn live_sheet_ids(doc: &LoroDoc) -> Result<Vec<SheetId>, SheetsError> {
    let order = doc.get_movable_list(SHEET_ORDER_CONTAINER);
    let sheets_map = doc.get_map(SHEETS_CONTAINER);
    let mut seen = HashSet::new();
    let mut result = Vec::with_capacity(order.len());

    for idx in 0..order.len() {
        let Some(ValueOrContainer::Value(LoroValue::String(raw_id))) = order.get(idx) else {
            continue;
        };
        let id_str = raw_id.to_string();
        if read_opt_map(&sheets_map, &id_str).is_none() {
            continue;
        }
        if seen.insert(id_str.clone()) {
            result.push(SheetId::parse(&id_str)?);
        }
    }
    Ok(result)
}

/// Deterministically resolves case-insensitive duplicate sheet names across `live_ids`
/// (which can arise after concurrent `AddSheet` or `RenameSheet` operations on separate peers).
pub(crate) fn resolve_unique_sheet_names(
    doc: &LoroDoc,
    live_ids: &[SheetId],
) -> Result<Vec<SheetName>, SheetsError> {
    let sheets_map = doc.get_map(SHEETS_CONTAINER);
    let mut used_lower: HashSet<String> = HashSet::with_capacity(live_ids.len());
    let mut resolved = Vec::with_capacity(live_ids.len());

    for sheet_id in live_ids {
        let entry = read_map(&sheets_map, sheet_id.as_str())?;
        let raw_name = read_string(&entry, FIELD_NAME)?;
        let base_name = SheetName::parse(&raw_name)?;
        let lower = base_name.as_str().to_lowercase();

        if used_lower.insert(lower) {
            resolved.push(base_name);
            continue;
        }

        let disambiguated = disambiguate_sheet_name(&base_name, &mut used_lower)?;
        resolved.push(disambiguated);
    }

    Ok(resolved)
}

fn disambiguate_sheet_name(
    base: &SheetName,
    used_lower: &mut HashSet<String>,
) -> Result<SheetName, SheetsError> {
    let mut suffix: u32 = 2;
    loop {
        let tag = format!(" ({suffix})");
        let max_prefix_chars = MAX_SHEET_NAME_CHARS.saturating_sub(tag.chars().count());
        let mut prefix: String = base.as_str().chars().take(max_prefix_chars).collect();
        while prefix.ends_with('\'') {
            prefix.pop();
        }
        let candidate_raw = if prefix.trim().is_empty() {
            format!("Sheet{tag}")
        } else {
            format!("{prefix}{tag}")
        };
        let candidate = SheetName::parse(&candidate_raw)?;
        if used_lower.insert(candidate.as_str().to_lowercase()) {
            return Ok(candidate);
        }
        suffix += 1;
    }
}

/// Reads all non-empty stored cells for a single sheet into a sorted [`BTreeMap`].
pub(crate) fn read_sheet_cells(
    sheet_cells_map: Option<&LoroMap>,
) -> Result<BTreeMap<CellRef, StoredCell>, SheetsError> {
    let mut cells = BTreeMap::new();
    let Some(map) = sheet_cells_map else {
        return Ok(cells);
    };

    for key in map.keys() {
        let key_str = key.to_string();
        let Some(json) = read_opt_string(map, &key_str) else {
            continue;
        };
        let cell_ref = CellRef::parse(&key_str)?;
        let stored: StoredCell = serde_json::from_str(&json).map_err(|err| {
            SheetsError::CorruptState(format!("invalid cell JSON for `{key_str}`: {err}"))
        })?;
        if !stored.value.is_empty() {
            cells.insert(cell_ref, stored);
        }
    }
    Ok(cells)
}

/// Reads the workbook main part [`PartPath`] from [`META_CONTAINER`].
pub(crate) fn read_main_part(doc: &LoroDoc) -> Result<PartPath, SheetsError> {
    let meta = doc.get_map(META_CONTAINER);
    let raw = read_string(&meta, FIELD_MAIN_PART)?;
    Ok(PartPath::parse(&raw)?)
}

/// Reads all [`Relationship`] entries from an `opcRels` entry map, sorted by [`RelId`].
pub(crate) fn read_rels_entries(rels_entry: &LoroMap) -> Result<Vec<Relationship>, SheetsError> {
    let entries_map = read_map(rels_entry, FIELD_ENTRIES)?;
    let mut keys: Vec<String> = entries_map.keys().map(|k| k.to_string()).collect();
    keys.sort();

    let mut rels = Vec::with_capacity(keys.len());
    for key in keys {
        let json = read_string(&entries_map, &key)?;
        let rel: Relationship = serde_json::from_str(&json).map_err(|err| {
            SheetsError::CorruptState(format!("invalid relationship JSON for `{key}`: {err}"))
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
