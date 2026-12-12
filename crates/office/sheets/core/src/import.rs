//! Pure, zero-I/O `.xlsx` → [`loro::LoroDoc`] import pipeline.

use std::collections::{BTreeMap, HashSet};

use loro::{LoroDoc, LoroMap};
use opc_core::{
    AssetStore, ContentType, OpcError, OpcPackage, PartPath, RawGuard, RelSource, Relationships,
    XmlFragment, extract_binary_part,
};

use crate::error::SheetsError;
use crate::schema::{
    CELLS_CONTAINER, FIELD_CANONICAL_HASH, FIELD_CONTENT_TYPE, FIELD_ENTRIES, FIELD_FORMULAS_DIRTY,
    FIELD_IS_WORKSHEET, FIELD_MAIN_PART, FIELD_NAME, FIELD_OOXML_ID, FIELD_PART_PATH, FIELD_RAW,
    FIELD_RAW_XML, FIELD_REL_ID, FIELD_SCHEMA_VERSION, FIELD_SHEET_ID, FIELD_STATE,
    FIELD_STRICT_OOXML, FIELD_WORKBOOK_CONTENT_TYPE, FIELD_WORKBOOK_RAW,
    FIELD_WORKBOOK_SHEETS_HASH, META_CONTAINER, OPC_ASSETS_CONTAINER, OPC_PARTS_CONTAINER,
    OPC_RELS_CONTAINER, OPC_TYPES_CONTAINER, SCHEMA_VERSION, SHEET_ORDER_CONTAINER,
    SHEETS_CONTAINER, StoredCell, WorkbookSheetEntry, canonical_rels_bytes,
    canonical_sheet_cells_bytes, canonical_workbook_sheets_bytes, loro_err,
};
use crate::types::{
    CellRef, is_shared_strings_rel_type, is_workbook_content_type, is_worksheet_rel_type,
};
use crate::xml_ops::{parse_shared_strings, parse_workbook_sheets, parse_worksheet_cells};

/// Imports an `.xlsx` OPC archive into a new [`LoroDoc`], offloading all binary media,
/// printer settings, VBA projects, embedded OLE objects, and non-UTF-8 assets through `assets`.
pub fn import_xlsx(
    package_bytes: &[u8],
    assets: &mut dyn AssetStore,
) -> Result<LoroDoc, SheetsError> {
    let package = OpcPackage::open(package_bytes)?;
    let main_part = package.main_document_part()?;
    let main_ct = package.content_type_of(&main_part).cloned();
    if !main_ct.as_ref().is_some_and(is_workbook_content_type) {
        return Err(SheetsError::NotWorkbook {
            part: main_part,
            content_type: main_ct.map(|ct| ct.as_str().to_owned()),
        });
    }
    let main_ct = main_ct.expect("checked workbook content type above");

    let doc = LoroDoc::new();

    // 1. Store [Content_Types].xml raw UTF-8 string for lossless passthrough.
    let ct_bytes = package.read_part(&PartPath::content_types())?.into_owned();
    let ct_fragment = XmlFragment::from_utf8(ct_bytes)?;
    let types_map = doc.get_map(OPC_TYPES_CONTAINER);
    types_map
        .insert(FIELD_RAW, ct_fragment.as_str())
        .map_err(loro_err)?;

    // 2. Parse workbook.xml and its ordered sheet list (`<sheets>`).
    let wb_bytes = package.read_part(&main_part)?.into_owned();
    let wb_fragment = XmlFragment::from_utf8(wb_bytes)?;
    let parsed_wb = parse_workbook_sheets(wb_fragment.as_str(), main_part.as_str())?;
    let wb_rels = package.rels_for(&RelSource::Part(main_part.clone()))?;

    let wb_entries: Vec<WorkbookSheetEntry> = parsed_wb
        .sheets
        .iter()
        .map(|s| WorkbookSheetEntry {
            ooxml_id: s.ooxml_id,
            name: s.name.clone(),
            state: s.state.clone(),
            rel_id: s.rel_id.clone(),
        })
        .collect();
    let wb_guard = RawGuard::new(wb_fragment, &canonical_workbook_sheets_bytes(&wb_entries));

    let meta_map = doc.get_map(META_CONTAINER);
    meta_map
        .insert(FIELD_SCHEMA_VERSION, SCHEMA_VERSION)
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_MAIN_PART, main_part.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_WORKBOOK_CONTENT_TYPE, main_ct.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_WORKBOOK_RAW, wb_guard.raw().as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(
            FIELD_WORKBOOK_SHEETS_HASH,
            wb_guard.canonical_hash().as_str(),
        )
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_STRICT_OOXML, parsed_wb.strict_ooxml)
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_FORMULAS_DIRTY, false)
        .map_err(loro_err)?;

    // 3. Parse sharedStrings.xml if referenced by workbook.xml.rels (kept verbatim in opcParts).
    let shared_strings = load_shared_strings(&package, &wb_rels)?;

    // 4. Import sheets, worksheet-level RawGuards, and per-sheet cell maps.
    let sheet_order = doc.get_movable_list(SHEET_ORDER_CONTAINER);
    let sheets_map = doc.get_map(SHEETS_CONTAINER);
    let cells_root_map = doc.get_map(CELLS_CONTAINER);
    let mut sheet_part_keys: HashSet<String> = HashSet::with_capacity(parsed_wb.sheets.len());

    for sheet_ref in &parsed_wb.sheets {
        let rel = wb_rels.get(&sheet_ref.rel_id).ok_or_else(|| {
            OpcError::MissingPart(format!(
                "sheet relationship {} in {}",
                sheet_ref.rel_id, main_part
            ))
        })?;
        let resolved = wb_rels.target_part(&sheet_ref.rel_id)?.ok_or_else(|| {
            OpcError::MissingPart(format!(
                "sheet relationship {} in {} does not target an internal part",
                sheet_ref.rel_id, main_part
            ))
        })?;
        let sheet_path = package
            .canonical_path(&resolved)
            .cloned()
            .unwrap_or(resolved);
        let sheet_ct = package
            .content_type_of(&sheet_path)
            .ok_or_else(|| OpcError::MissingContentType(sheet_path.clone()))?
            .clone();
        let sheet_bytes = package.read_part(&sheet_path)?.into_owned();
        let sheet_fragment = XmlFragment::from_utf8(sheet_bytes)?;

        let rel_is_worksheet = is_worksheet_rel_type(rel.rel_type.as_str());
        let (is_worksheet, stored_cells) = if rel_is_worksheet {
            let parsed_ws = parse_worksheet_cells(
                sheet_fragment.as_str(),
                &shared_strings,
                sheet_path.as_str(),
            )?;
            let mut map: BTreeMap<CellRef, StoredCell> = BTreeMap::new();
            for (cell_ref, parsed_cell) in parsed_ws.cells {
                map.insert(
                    cell_ref,
                    StoredCell {
                        value: parsed_cell.value,
                        style_idx: parsed_cell.style_idx,
                    },
                );
            }
            (parsed_ws.is_worksheet, map)
        } else {
            (false, BTreeMap::new())
        };

        let sheet_guard =
            RawGuard::new(sheet_fragment, &canonical_sheet_cells_bytes(&stored_cells));

        let sheet_entry = sheets_map
            .insert_container(sheet_ref.sheet_id.as_str(), LoroMap::new())
            .map_err(loro_err)?;
        sheet_entry
            .insert(FIELD_SHEET_ID, sheet_ref.sheet_id.as_str())
            .map_err(loro_err)?;
        sheet_entry
            .insert(FIELD_OOXML_ID, i64::from(sheet_ref.ooxml_id))
            .map_err(loro_err)?;
        sheet_entry
            .insert(FIELD_NAME, sheet_ref.name.as_str())
            .map_err(loro_err)?;
        sheet_entry
            .insert(FIELD_REL_ID, sheet_ref.rel_id.as_str())
            .map_err(loro_err)?;
        sheet_entry
            .insert(FIELD_PART_PATH, sheet_path.as_str())
            .map_err(loro_err)?;
        sheet_entry
            .insert(FIELD_CONTENT_TYPE, sheet_ct.as_str())
            .map_err(loro_err)?;
        sheet_entry
            .insert(FIELD_STATE, sheet_ref.state.as_deref().unwrap_or(""))
            .map_err(loro_err)?;
        sheet_entry
            .insert(FIELD_IS_WORKSHEET, is_worksheet)
            .map_err(loro_err)?;
        sheet_entry
            .insert(FIELD_RAW_XML, sheet_guard.raw().as_str())
            .map_err(loro_err)?;
        sheet_entry
            .insert(FIELD_CANONICAL_HASH, sheet_guard.canonical_hash().as_str())
            .map_err(loro_err)?;

        let sheet_cells_map = cells_root_map
            .insert_container(sheet_ref.sheet_id.as_str(), LoroMap::new())
            .map_err(loro_err)?;
        for (cell_ref, stored) in &stored_cells {
            let json = serde_json::to_string(stored)
                .map_err(|err| SheetsError::CorruptState(err.to_string()))?;
            sheet_cells_map
                .insert(&cell_ref.to_a1(), json.as_str())
                .map_err(loro_err)?;
        }

        sheet_order
            .push(sheet_ref.sheet_id.as_str())
            .map_err(loro_err)?;
        sheet_part_keys.insert(sheet_path.opc_key());
    }

    // 5. Import all remaining parts: .rels -> opcRels, UTF-8 XML -> opcParts, binaries -> AssetStore.
    let parts_map = doc.get_map(OPC_PARTS_CONTAINER);
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let main_key = main_part.opc_key();

    for path in package.part_paths() {
        let key = path.opc_key();
        if path.is_content_types() || key == main_key || sheet_part_keys.contains(&key) {
            continue;
        }

        if path.is_rels_part() {
            let raw_bytes = package.read_part(path)?.into_owned();
            if let Some(source) = path.rels_source()
                && let Ok(fragment) = XmlFragment::from_utf8(raw_bytes.clone())
            {
                let parsed_rels = Relationships::parse(source, &raw_bytes)?;
                let rel_vec: Vec<opc_core::Relationship> = parsed_rels.iter().cloned().collect();
                let rels_guard = RawGuard::new(fragment, &canonical_rels_bytes(&rel_vec));

                let entry = rels_map
                    .insert_container(path.as_str(), LoroMap::new())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_RAW, rels_guard.raw().as_str())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_CANONICAL_HASH, rels_guard.canonical_hash().as_str())
                    .map_err(loro_err)?;
                let entries_map = entry
                    .insert_container(FIELD_ENTRIES, LoroMap::new())
                    .map_err(loro_err)?;
                for rel in &rel_vec {
                    let json = serde_json::to_string(rel)
                        .map_err(|err| SheetsError::CorruptState(err.to_string()))?;
                    entries_map
                        .insert(rel.id.as_str(), json.as_str())
                        .map_err(loro_err)?;
                }
                continue;
            }
        }

        let ct = package
            .content_type_of(path)
            .ok_or_else(|| OpcError::MissingContentType(path.clone()))?;

        if is_inline_xml_part(path, ct) {
            let raw_bytes = package.read_part(path)?.into_owned();
            if let Ok(fragment) = XmlFragment::from_utf8(raw_bytes) {
                let entry = parts_map
                    .insert_container(path.as_str(), LoroMap::new())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_RAW, fragment.as_str())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_CONTENT_TYPE, ct.as_str())
                    .map_err(loro_err)?;
                continue;
            }
        }

        // Binary media, printer settings, VBA projects, OLE embeddings, or non-UTF-8 parts.
        let desc = extract_binary_part(&package, path, assets)?;
        let desc_json = serde_json::to_string(&desc)
            .map_err(|err| SheetsError::CorruptState(err.to_string()))?;
        assets_map
            .insert(path.as_str(), desc_json.as_str())
            .map_err(loro_err)?;
    }

    doc.commit();
    Ok(doc)
}

fn load_shared_strings(
    package: &OpcPackage,
    wb_rels: &Relationships,
) -> Result<Vec<String>, SheetsError> {
    let Some(rel) = wb_rels
        .iter()
        .find(|r| is_shared_strings_rel_type(r.rel_type.as_str()))
    else {
        return Ok(Vec::new());
    };
    let Some(resolved) = wb_rels.target_part(&rel.id)? else {
        return Ok(Vec::new());
    };
    let Some(canonical) = package.canonical_path(&resolved).cloned() else {
        return Ok(Vec::new());
    };
    let raw_bytes = package.read_part(&canonical)?.into_owned();
    let fragment = XmlFragment::from_utf8(raw_bytes)?;
    parse_shared_strings(fragment.as_str(), canonical.as_str())
}

/// Returns `true` for non-media OOXML XML parts stored as UTF-8 text in Loro.
///
/// Media (`image/*`, `audio/*`, `video/*`, `font/*`), `/xl/media/*`, `/xl/fonts/*`,
/// `/xl/embeddings/*`, `/xl/printerSettings/*`, and binary `.bin` parts (such as
/// `vbaProject.bin` and `printerSettings1.bin`) always return `false` so they are
/// offloaded through [`AssetStore`] rather than inlined in Loro.
fn is_inline_xml_part(path: &PartPath, ct: &ContentType) -> bool {
    let lower_path = path.opc_key();
    if lower_path.starts_with("/xl/media/")
        || lower_path.starts_with("/xl/fonts/")
        || lower_path.starts_with("/xl/embeddings/")
        || lower_path.starts_with("/xl/printersettings/")
    {
        return false;
    }

    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
    {
        return false;
    }

    let media = ct.media_type().to_ascii_lowercase();
    if media.starts_with("image/")
        || media.starts_with("audio/")
        || media.starts_with("video/")
        || media.starts_with("font/")
        || media.contains("font")
        || media.contains("vbaproject")
        || media.contains("printersettings")
        || media.contains("oleobject")
    {
        return false;
    }

    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("xml") || ext.eq_ignore_ascii_case("vml"))
    {
        return true;
    }

    media.ends_with("+xml") || media == "application/xml" || media == "text/xml"
}
