//! Typed SpreadsheetML edit operations applied atomically to [`loro::LoroDoc`].

use std::collections::{BTreeMap, HashSet};

use loro::{LoroDoc, LoroMap, LoroMovableList, LoroValue, ValueOrContainer};
use opc_core::{
    AssetDescriptor, AssetStore, ContentType, EditSummary, IdSource, PartPath, RawGuard, RelId,
    RelSource, RelType, Relationship, RelationshipTarget, XmlFragment,
};
use serde::{Deserialize, Serialize};

use crate::error::SheetsError;
use crate::export::collect_calc_chain_part_keys;
use crate::schema::{
    CELLS_CONTAINER, FIELD_CANONICAL_HASH, FIELD_CONTENT_TYPE, FIELD_ENTRIES, FIELD_FORMULAS_DIRTY,
    FIELD_IS_WORKSHEET, FIELD_NAME, FIELD_OOXML_ID, FIELD_PART_PATH, FIELD_RAW_XML, FIELD_REL_ID,
    FIELD_SHEET_ID, FIELD_STATE, FIELD_STRICT_OOXML, META_CONTAINER, OPC_ASSETS_CONTAINER,
    OPC_PARTS_CONTAINER, OPC_RELS_CONTAINER, SHEET_ORDER_CONTAINER, SHEETS_CONTAINER, StoredCell,
    canonical_sheet_cells_bytes, derive_id_seed, find_opc_map_key, live_sheet_ids, loro_err,
    read_bool_or, read_i64, read_main_part, read_map, read_opt_map, read_opt_string,
    read_rels_entries, read_sheet_cells, read_string,
};
use crate::types::{
    CellRef, CellValue, MAX_OOXML_SHEET_ID, MIN_OOXML_SHEET_ID, SheetId, SheetName,
    WORKSHEET_CONTENT_TYPE, WORKSHEET_REL_TYPE, WORKSHEET_REL_TYPE_STRICT,
};
use crate::xml_ops::blank_worksheet_xml;

/// Typed, CRDT-safe edit operations supported by [`crate::SheetsEngine`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SheetEditOp {
    /// Sets a cell's typed value or formula on `sheet_id`, preserving any existing style index.
    ///
    /// Passing [`CellValue::Empty`] clears the cell identically to [`SheetEditOp::ClearCell`].
    SetCell {
        /// Target worksheet identifier.
        sheet_id: SheetId,
        /// Canonical cell coordinate (for example `B2`).
        cell: CellRef,
        /// New cell value or formula.
        value: CellValue,
    },
    /// Clears a cell's value/formula on `sheet_id`.
    ClearCell {
        /// Target worksheet identifier.
        sheet_id: SheetId,
        /// Canonical cell coordinate to clear.
        cell: CellRef,
    },
    /// Adds a new blank worksheet under `new_sheet_id` and `name`.
    AddSheet {
        /// Fresh unique identifier for the new worksheet.
        new_sheet_id: SheetId,
        /// Validated Excel sheet tab name (must be case-insensitively unique).
        name: SheetName,
        /// Optional zero-based insertion index among live sheets (defaults to appending at end).
        insert_at: Option<usize>,
    },
    /// Renames an existing sheet, rejecting case-insensitive collisions with other live sheets.
    RenameSheet {
        /// Target sheet identifier.
        sheet_id: SheetId,
        /// New validated Excel sheet tab name.
        new_name: SheetName,
    },
    /// Deletes a sheet and cleans up its workbook entry, relationships, and `[Content_Types]`.
    ///
    /// Refuses to delete the last remaining sheet in the workbook per ECMA-376.
    DeleteSheet {
        /// Sheet to remove.
        sheet_id: SheetId,
    },
    /// Moves a sheet to a new zero-based position in the live sheet order.
    ReorderSheet {
        /// Sheet to move.
        sheet_id: SheetId,
        /// Destination zero-based index among live sheets.
        to_index: usize,
    },
    /// Replaces an existing offloaded binary media/VBA/printer part through [`AssetStore`].
    ReplaceMediaAsset {
        /// Canonical OPC path of the binary part (for example `/xl/media/image1.png`).
        part_path: PartPath,
        /// New raw binary payload bytes.
        bytes: Vec<u8>,
        /// Content type of the replacement payload.
        content_type: ContentType,
    },
}

/// Applies a single [`SheetEditOp`] to `doc`, commits the Loro transaction, and returns an
/// [`EditSummary`] naming every OPC part affected.
pub fn apply_sheet_edit(
    doc: &LoroDoc,
    op: &SheetEditOp,
    assets: &mut dyn AssetStore,
) -> Result<EditSummary, SheetsError> {
    let touched = match op {
        SheetEditOp::SetCell {
            sheet_id,
            cell,
            value,
        } => apply_set_cell(doc, sheet_id, *cell, value)?,
        SheetEditOp::ClearCell { sheet_id, cell } => apply_clear_cell(doc, sheet_id, *cell)?,
        SheetEditOp::AddSheet {
            new_sheet_id,
            name,
            insert_at,
        } => apply_add_sheet(doc, new_sheet_id, name, *insert_at)?,
        SheetEditOp::RenameSheet { sheet_id, new_name } => {
            apply_rename_sheet(doc, sheet_id, new_name)?
        }
        SheetEditOp::DeleteSheet { sheet_id } => apply_delete_sheet(doc, sheet_id)?,
        SheetEditOp::ReorderSheet { sheet_id, to_index } => {
            apply_reorder_sheet(doc, sheet_id, *to_index)?
        }
        SheetEditOp::ReplaceMediaAsset {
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

fn lookup_editable_worksheet(
    doc: &LoroDoc,
    sheet_id: &SheetId,
) -> Result<(PartPath, LoroMap), SheetsError> {
    let sheets_map = doc.get_map(SHEETS_CONTAINER);
    let sheet_entry = read_opt_map(&sheets_map, sheet_id.as_str())
        .ok_or_else(|| SheetsError::SheetNotFound(sheet_id.clone()))?;
    if !read_bool_or(&sheet_entry, FIELD_IS_WORKSHEET, true) {
        return Err(SheetsError::NotAWorksheet(sheet_id.clone()));
    }
    let sheet_path = PartPath::parse(&read_string(&sheet_entry, FIELD_PART_PATH)?)?;

    let cells_root = doc.get_map(CELLS_CONTAINER);
    let sheet_cells = match read_opt_map(&cells_root, sheet_id.as_str()) {
        Some(existing) => existing,
        None => cells_root
            .insert_container(sheet_id.as_str(), LoroMap::new())
            .map_err(loro_err)?,
    };
    Ok((sheet_path, sheet_cells))
}

fn read_existing_cell(sheet_cells: &LoroMap, key: &str) -> Result<Option<StoredCell>, SheetsError> {
    let Some(json) = read_opt_string(sheet_cells, key) else {
        return Ok(None);
    };
    let stored: StoredCell = serde_json::from_str(&json).map_err(|err| {
        SheetsError::CorruptState(format!("invalid cell JSON for `{key}`: {err}"))
    })?;
    Ok(Some(stored))
}

fn apply_set_cell(
    doc: &LoroDoc,
    sheet_id: &SheetId,
    cell: CellRef,
    value: &CellValue,
) -> Result<Vec<PartPath>, SheetsError> {
    let normalized = value
        .clone()
        .normalize()
        .map_err(SheetsError::NonFiniteNumber)?;
    if normalized.is_empty() {
        return apply_clear_cell(doc, sheet_id, cell);
    }

    let (sheet_path, sheet_cells) = lookup_editable_worksheet(doc, sheet_id)?;
    let cell_key = cell.to_a1();
    let existing = read_existing_cell(&sheet_cells, &cell_key)?;
    let old_was_formula = existing.as_ref().is_some_and(|c| c.value.is_formula());
    let new_is_formula = normalized.is_formula();
    let style_idx = existing.and_then(|c| c.style_idx);

    let stored = StoredCell {
        value: normalized,
        style_idx,
    };
    let json =
        serde_json::to_string(&stored).map_err(|err| SheetsError::CorruptState(err.to_string()))?;
    sheet_cells
        .insert(&cell_key, json.as_str())
        .map_err(loro_err)?;

    let mut touched = vec![sheet_path];
    if old_was_formula || new_is_formula {
        mark_formulas_dirty(doc, &mut touched)?;
    }
    Ok(touched)
}

fn apply_clear_cell(
    doc: &LoroDoc,
    sheet_id: &SheetId,
    cell: CellRef,
) -> Result<Vec<PartPath>, SheetsError> {
    let (sheet_path, sheet_cells) = lookup_editable_worksheet(doc, sheet_id)?;
    let cell_key = cell.to_a1();
    let existing = read_existing_cell(&sheet_cells, &cell_key)?;
    let old_was_formula = existing.as_ref().is_some_and(|c| c.value.is_formula());

    sheet_cells.delete(&cell_key).map_err(loro_err)?;

    let mut touched = vec![sheet_path];
    if old_was_formula {
        mark_formulas_dirty(doc, &mut touched)?;
    }
    Ok(touched)
}

fn mark_formulas_dirty(doc: &LoroDoc, touched: &mut Vec<PartPath>) -> Result<(), SheetsError> {
    let meta = doc.get_map(META_CONTAINER);
    meta.insert(FIELD_FORMULAS_DIRTY, true).map_err(loro_err)?;

    let main_part = read_main_part(doc)?;
    let calc_keys = collect_calc_chain_part_keys(doc, &main_part);
    if !calc_keys.is_empty() {
        let parts_map = doc.get_map(OPC_PARTS_CONTAINER);
        let mut sorted_part_keys: Vec<String> = parts_map.keys().map(|k| k.to_string()).collect();
        sorted_part_keys.sort();
        for key in sorted_part_keys {
            if let Ok(path) = PartPath::parse(&key)
                && calc_keys.contains(&path.opc_key())
            {
                push_unique_path(touched, path);
            }
        }
        let rels_map = doc.get_map(OPC_RELS_CONTAINER);
        let wb_rels_path = main_part.rels_part_path();
        let actual_wb_rels = find_opc_map_key(&rels_map, &wb_rels_path)
            .and_then(|k| PartPath::parse(&k).ok())
            .unwrap_or(wb_rels_path);
        push_unique_path(touched, actual_wb_rels);
        push_unique_path(touched, PartPath::content_types());
    }
    Ok(())
}

fn apply_add_sheet(
    doc: &LoroDoc,
    new_sheet_id: &SheetId,
    name: &SheetName,
    insert_at: Option<usize>,
) -> Result<Vec<PartPath>, SheetsError> {
    let sheets_map = doc.get_map(SHEETS_CONTAINER);
    if read_opt_map(&sheets_map, new_sheet_id.as_str()).is_some() {
        return Err(SheetsError::DuplicateSheetId(new_sheet_id.clone()));
    }

    let live_ids = live_sheet_ids(doc)?;
    for id in &live_ids {
        let entry = read_map(&sheets_map, id.as_str())?;
        let existing_name = SheetName::parse(&read_string(&entry, FIELD_NAME)?)?;
        if existing_name.eq_excel(name) {
            return Err(SheetsError::DuplicateSheetName(name.clone()));
        }
    }

    let main_part = read_main_part(doc)?;
    let meta = doc.get_map(META_CONTAINER);
    let strict_ooxml = read_bool_or(&meta, FIELD_STRICT_OOXML, false);

    // Collect existing OOXML sheetIds and part paths for collision checks.
    let mut used_ooxml_ids: HashSet<u32> = HashSet::new();
    let mut used_part_keys: HashSet<String> = HashSet::new();
    for key in sheets_map.keys() {
        if let Some(entry) = read_opt_map(&sheets_map, &key) {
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

    let id_source = IdSource::new(derive_id_seed(0, new_sheet_id.as_str()));

    let new_ooxml_id = match new_sheet_id.ooxml_numeric_id() {
        Some(n) if !used_ooxml_ids.contains(&n) => n,
        _ => loop {
            let candidate = id_source
                .next_in(u64::from(MIN_OOXML_SHEET_ID)..u64::from(MAX_OOXML_SHEET_ID))
                as u32;
            if !used_ooxml_ids.contains(&candidate) {
                break candidate;
            }
        },
    };

    let ws_dir = format!("{}/worksheets", main_part.dir());
    let new_part_path = loop {
        let suffix = id_source.next_in(10_000..1_000_000_000);
        let candidate = PartPath::parse(&format!("{ws_dir}/sheet_{suffix}.xml"))?;
        if !used_part_keys.contains(&candidate.opc_key()) {
            break candidate;
        }
    };

    // Allocate unique RelId in workbook.xml.rels (case-insensitive lookup).
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let wb_rels_path = main_part.rels_part_path();
    let (actual_wb_rels_path, wb_rels_entry) = match find_opc_map_key(&rels_map, &wb_rels_path)
        .and_then(|key| read_opt_map(&rels_map, &key).map(|entry| (key, entry)))
    {
        Some((key, existing)) => (PartPath::parse(&key)?, existing),
        None => {
            let created = rels_map
                .insert_container(wb_rels_path.as_str(), LoroMap::new())
                .map_err(loro_err)?;
            created
                .insert_container(FIELD_ENTRIES, LoroMap::new())
                .map_err(loro_err)?;
            (wb_rels_path, created)
        }
    };
    let wb_rels_entries = read_map(&wb_rels_entry, FIELD_ENTRIES)?;
    let new_rel_id: RelId = loop {
        let candidate = id_source.next_rel_id();
        if wb_rels_entries.get(candidate.as_str()).is_none() {
            break candidate;
        }
    };

    let rel_target = RelSource::Part(main_part.clone()).relative_target(&new_part_path);
    let ws_rel_type = RelType::parse(if strict_ooxml {
        WORKSHEET_REL_TYPE_STRICT
    } else {
        WORKSHEET_REL_TYPE
    })?;
    let new_wb_rel = Relationship {
        id: new_rel_id.clone(),
        rel_type: ws_rel_type,
        target: RelationshipTarget::Internal(rel_target),
    };
    let wb_rel_json = serde_json::to_string(&new_wb_rel)
        .map_err(|err| SheetsError::CorruptState(err.to_string()))?;
    wb_rels_entries
        .insert(new_rel_id.as_str(), wb_rel_json.as_str())
        .map_err(loro_err)?;

    // Build blank worksheet XML and its RawGuard.
    let blank_xml = blank_worksheet_xml(strict_ooxml);
    let empty_cells: BTreeMap<CellRef, StoredCell> = BTreeMap::new();
    let sheet_guard = RawGuard::new(
        XmlFragment::new(blank_xml),
        &canonical_sheet_cells_bytes(&empty_cells),
    );

    let new_sheet_entry = sheets_map
        .insert_container(new_sheet_id.as_str(), LoroMap::new())
        .map_err(loro_err)?;
    new_sheet_entry
        .insert(FIELD_SHEET_ID, new_sheet_id.as_str())
        .map_err(loro_err)?;
    new_sheet_entry
        .insert(FIELD_OOXML_ID, i64::from(new_ooxml_id))
        .map_err(loro_err)?;
    new_sheet_entry
        .insert(FIELD_NAME, name.as_str())
        .map_err(loro_err)?;
    new_sheet_entry
        .insert(FIELD_REL_ID, new_rel_id.as_str())
        .map_err(loro_err)?;
    new_sheet_entry
        .insert(FIELD_PART_PATH, new_part_path.as_str())
        .map_err(loro_err)?;
    new_sheet_entry
        .insert(FIELD_CONTENT_TYPE, WORKSHEET_CONTENT_TYPE)
        .map_err(loro_err)?;
    new_sheet_entry.insert(FIELD_STATE, "").map_err(loro_err)?;
    new_sheet_entry
        .insert(FIELD_IS_WORKSHEET, true)
        .map_err(loro_err)?;
    new_sheet_entry
        .insert(FIELD_RAW_XML, sheet_guard.raw().as_str())
        .map_err(loro_err)?;
    new_sheet_entry
        .insert(FIELD_CANONICAL_HASH, sheet_guard.canonical_hash().as_str())
        .map_err(loro_err)?;

    let cells_root = doc.get_map(CELLS_CONTAINER);
    cells_root
        .insert_container(new_sheet_id.as_str(), LoroMap::new())
        .map_err(loro_err)?;

    let sheet_order = doc.get_movable_list(SHEET_ORDER_CONTAINER);
    let target_live_idx = insert_at.unwrap_or(live_ids.len()).min(live_ids.len());
    let raw_insert_idx = raw_insert_index_for_live_pos(&sheet_order, &live_ids, target_live_idx);
    sheet_order
        .insert(raw_insert_idx, new_sheet_id.as_str())
        .map_err(loro_err)?;

    Ok(vec![
        main_part,
        actual_wb_rels_path,
        new_part_path,
        PartPath::content_types(),
    ])
}

fn apply_rename_sheet(
    doc: &LoroDoc,
    sheet_id: &SheetId,
    new_name: &SheetName,
) -> Result<Vec<PartPath>, SheetsError> {
    let sheets_map = doc.get_map(SHEETS_CONTAINER);
    let sheet_entry = read_opt_map(&sheets_map, sheet_id.as_str())
        .ok_or_else(|| SheetsError::SheetNotFound(sheet_id.clone()))?;

    let live_ids = live_sheet_ids(doc)?;
    for other_id in &live_ids {
        if other_id == sheet_id {
            continue;
        }
        let other_entry = read_map(&sheets_map, other_id.as_str())?;
        let other_name = SheetName::parse(&read_string(&other_entry, FIELD_NAME)?)?;
        if other_name.eq_excel(new_name) {
            return Err(SheetsError::DuplicateSheetName(new_name.clone()));
        }
    }

    sheet_entry
        .insert(FIELD_NAME, new_name.as_str())
        .map_err(loro_err)?;

    let main_part = read_main_part(doc)?;
    Ok(vec![main_part])
}

fn apply_delete_sheet(doc: &LoroDoc, sheet_id: &SheetId) -> Result<Vec<PartPath>, SheetsError> {
    let sheets_map = doc.get_map(SHEETS_CONTAINER);
    let sheet_entry = read_opt_map(&sheets_map, sheet_id.as_str())
        .ok_or_else(|| SheetsError::SheetNotFound(sheet_id.clone()))?;

    let live_ids = live_sheet_ids(doc)?;
    if live_ids.len() <= 1 && live_ids.iter().any(|id| id == sheet_id) {
        return Err(SheetsError::CannotDeleteLastSheet(sheet_id.clone()));
    }

    let main_part = read_main_part(doc)?;
    let wb_rels_path = main_part.rels_part_path();
    let sheet_path = PartPath::parse(&read_string(&sheet_entry, FIELD_PART_PATH)?)?;
    let rel_id = read_string(&sheet_entry, FIELD_REL_ID)?;

    // Check whether the deleted sheet contained formulas so stale calcChain.xml is dropped.
    let cells_root = doc.get_map(CELLS_CONTAINER);
    let had_formulas = read_sheet_cells(read_opt_map(&cells_root, sheet_id.as_str()).as_ref())?
        .values()
        .any(|c| c.value.is_formula());

    // 1. Remove sheet from `sheets`, `cells`, and `sheetOrder`.
    sheets_map.delete(sheet_id.as_str()).map_err(loro_err)?;
    cells_root.delete(sheet_id.as_str()).map_err(loro_err)?;

    let sheet_order = doc.get_movable_list(SHEET_ORDER_CONTAINER);
    let mut idx = sheet_order.len();
    while idx > 0 {
        idx -= 1;
        if let Some(ValueOrContainer::Value(LoroValue::String(s))) = sheet_order.get(idx)
            && s.as_str() == sheet_id.as_str()
        {
            sheet_order.delete(idx, 1).map_err(loro_err)?;
        }
    }

    // 2. Remove the sheet's relationship from workbook.xml.rels (case-insensitive lookup).
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let actual_wb_rels_path = if let Some(wb_rels_key) = find_opc_map_key(&rels_map, &wb_rels_path)
    {
        if let Some(wb_rels_entry) = read_opt_map(&rels_map, &wb_rels_key)
            && let Ok(entries_map) = read_map(&wb_rels_entry, FIELD_ENTRIES)
        {
            entries_map.delete(&rel_id).map_err(loro_err)?;
        }
        PartPath::parse(&wb_rels_key)?
    } else {
        wb_rels_path.clone()
    };

    let mut touched = vec![main_part, actual_wb_rels_path, sheet_path.clone()];

    // 3. Remove the sheet's own .rels part if present (case-insensitive lookup).
    let sheet_rels_path = sheet_path.rels_part_path();
    if let Some(sheet_rels_key) = find_opc_map_key(&rels_map, &sheet_rels_path) {
        rels_map.delete(&sheet_rels_key).map_err(loro_err)?;
        push_unique_path(&mut touched, PartPath::parse(&sheet_rels_key)?);
    }

    // 4. Prune any back-references to the deleted sheet from other .rels parts.
    let mut other_rels_keys: Vec<String> = rels_map.keys().map(|k| k.to_string()).collect();
    other_rels_keys.sort();
    for key in other_rels_keys {
        let Ok(rels_path) = PartPath::parse(&key) else {
            continue;
        };
        if rels_path.eq_opc(&wb_rels_path) {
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
                && resolved.eq_opc(&sheet_path)
            {
                let entries_map = read_map(&rels_entry, FIELD_ENTRIES)?;
                entries_map.delete(rel.id.as_str()).map_err(loro_err)?;
                modified = true;
            }
        }
        if modified {
            push_unique_path(&mut touched, rels_path);
        }
    }

    if had_formulas {
        mark_formulas_dirty(doc, &mut touched)?;
    }

    push_unique_path(&mut touched, PartPath::content_types());
    Ok(touched)
}

fn apply_reorder_sheet(
    doc: &LoroDoc,
    sheet_id: &SheetId,
    to_index: usize,
) -> Result<Vec<PartPath>, SheetsError> {
    let sheets_map = doc.get_map(SHEETS_CONTAINER);
    if read_opt_map(&sheets_map, sheet_id.as_str()).is_none() {
        return Err(SheetsError::SheetNotFound(sheet_id.clone()));
    }

    let live_ids = live_sheet_ids(doc)?;
    let live_len = live_ids.len();
    if to_index >= live_len {
        return Err(SheetsError::SheetIndexOutOfBounds {
            index: to_index,
            len: live_len,
        });
    }

    let sheet_order = doc.get_movable_list(SHEET_ORDER_CONTAINER);
    deduplicate_sheet_order(&sheet_order)?;

    let from_raw = find_raw_index(&sheet_order, sheet_id.as_str())
        .ok_or_else(|| SheetsError::SheetNotFound(sheet_id.clone()))?;
    let target_sheet_id = &live_ids[to_index];
    let to_raw = find_raw_index(&sheet_order, target_sheet_id.as_str())
        .ok_or_else(|| SheetsError::SheetNotFound(target_sheet_id.clone()))?;

    if from_raw != to_raw {
        sheet_order.mov(from_raw, to_raw).map_err(loro_err)?;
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
) -> Result<Vec<PartPath>, SheetsError> {
    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let existing_key = find_opc_map_key(&assets_map, part_path)
        .ok_or_else(|| SheetsError::AssetNotFound(part_path.clone()))?;

    let existing_json = read_string(&assets_map, &existing_key)?;
    let existing_desc: AssetDescriptor = serde_json::from_str(&existing_json)
        .map_err(|err| SheetsError::CorruptState(err.to_string()))?;

    let new_desc = assets
        .put_asset(bytes, content_type)
        .map_err(opc_core::OpcError::Asset)?;
    let new_json = serde_json::to_string(&new_desc)
        .map_err(|err| SheetsError::CorruptState(err.to_string()))?;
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

fn deduplicate_sheet_order(order: &LoroMovableList) -> Result<(), SheetsError> {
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

fn find_raw_index(order: &LoroMovableList, sheet_id: &str) -> Option<usize> {
    for idx in 0..order.len() {
        if let Some(ValueOrContainer::Value(LoroValue::String(s))) = order.get(idx)
            && s.as_str() == sheet_id
        {
            return Some(idx);
        }
    }
    None
}

fn raw_insert_index_for_live_pos(
    order: &LoroMovableList,
    live_ids: &[SheetId],
    live_pos: usize,
) -> usize {
    match live_ids.get(live_pos) {
        Some(next_id) => find_raw_index(order, next_id.as_str()).unwrap_or(order.len()),
        None => order.len(),
    }
}

fn push_unique_path(paths: &mut Vec<PartPath>, path: PartPath) {
    if !paths.iter().any(|existing| existing.eq_opc(&path)) {
        paths.push(path);
    }
}

#[cfg(test)]
mod test;
