//! Pure, zero-I/O [`loro::LoroDoc`] → `.xlsx` export pipeline with `RawGuard` passthrough.

use std::collections::{BTreeMap, HashSet};

use loro::LoroDoc;
use opc_core::{
    AssetDescriptor, AssetStore, ContentType, IdSource, OpcPackage, PartPath, RawGuard, RelId,
    RelSource, RelType, Relationship, RelationshipTarget, Relationships, Sha256Hex, XmlFragment,
    materialize_binary_part,
};

use crate::error::SheetsError;
use crate::schema::{
    CELLS_CONTAINER, FIELD_CANONICAL_HASH, FIELD_CONTENT_TYPE, FIELD_FORMULAS_DIRTY,
    FIELD_IS_WORKSHEET, FIELD_OOXML_ID, FIELD_PART_PATH, FIELD_RAW, FIELD_RAW_XML, FIELD_REL_ID,
    FIELD_STATE, FIELD_STRICT_OOXML, FIELD_WORKBOOK_CONTENT_TYPE, FIELD_WORKBOOK_RAW,
    FIELD_WORKBOOK_SHEETS_HASH, META_CONTAINER, OPC_ASSETS_CONTAINER, OPC_PARTS_CONTAINER,
    OPC_RELS_CONTAINER, OPC_TYPES_CONTAINER, SHEETS_CONTAINER, WorkbookSheetEntry,
    canonical_rels_bytes, canonical_sheet_cells_bytes, canonical_workbook_sheets_bytes,
    derive_id_seed, find_opc_map_key, live_sheet_ids, read_bool_or, read_i64, read_main_part,
    read_map, read_opt_map, read_opt_string, read_rels_entries, read_sheet_cells, read_string,
    resolve_unique_sheet_names,
};
use crate::types::{
    MAX_OOXML_SHEET_ID, MIN_OOXML_SHEET_ID, SheetName, WORKSHEET_CONTENT_TYPE, WORKSHEET_REL_TYPE,
    WORKSHEET_REL_TYPE_STRICT, is_calc_chain_rel_type, is_shared_strings_rel_type,
};
use crate::xml_ops::{
    blank_worksheet_xml, parse_shared_strings, rewrite_workbook_sheets, rewrite_worksheet_xml,
};

/// Exports a [`LoroDoc`] back into valid `.xlsx` archive bytes.
///
/// Untouched worksheets, untouched `workbook.xml`, untouched `sharedStrings.xml`, `styles.xml`,
/// charts, drawings, `.rels` parts, and `[Content_Types].xml` are emitted byte-identically via
/// [`RawGuard`]. All offloaded binary assets are fetched from `assets` and verified against
/// their recorded SHA-256 digest and byte length.
pub fn export_xlsx(doc: &LoroDoc, assets: &dyn AssetStore) -> Result<Vec<u8>, SheetsError> {
    let mut package = OpcPackage::new();

    // 1. Seed [Content_Types].xml first so unmodified parts never mark it dirty.
    let types_map = doc.get_map(OPC_TYPES_CONTAINER);
    let raw_ct = read_string(&types_map, FIELD_RAW)?;
    package.write_part(PartPath::content_types(), raw_ct.into_bytes(), None)?;

    let meta_map = doc.get_map(META_CONTAINER);
    let main_part = read_main_part(doc)?;
    let main_ct = ContentType::parse(&read_string(&meta_map, FIELD_WORKBOOK_CONTENT_TYPE)?)?;
    let wb_raw = read_string(&meta_map, FIELD_WORKBOOK_RAW)?;
    let wb_sheets_hash = Sha256Hex::parse(&read_string(&meta_map, FIELD_WORKBOOK_SHEETS_HASH)?)?;
    let strict_ooxml = read_bool_or(&meta_map, FIELD_STRICT_OOXML, false);
    let formulas_dirty = read_bool_or(&meta_map, FIELD_FORMULAS_DIRTY, false);

    // Lazily parse sharedStrings.xml only if at least one worksheet is dirty.
    let mut cached_shared_strings: Option<Vec<String>> = None;

    // 2. Export live sheets in converged CRDT order, deterministically resolving any
    // colliding OOXML sheetIds or case-insensitive names across concurrent peers.
    let sheets_map = doc.get_map(SHEETS_CONTAINER);
    let cells_root_map = doc.get_map(CELLS_CONTAINER);
    let live_ids = live_sheet_ids(doc)?;
    let resolved_names = resolve_unique_sheet_names(doc, &live_ids)?;

    let mut wb_entries: Vec<WorkbookSheetEntry> = Vec::with_capacity(live_ids.len().max(1));
    let mut used_ooxml_ids: HashSet<u32> = HashSet::with_capacity(live_ids.len());
    let mut required_wb_sheet_rels: Vec<(RelId, PartPath, bool)> = Vec::new();

    for (sheet_id, sheet_name) in live_ids.iter().zip(resolved_names) {
        let sheet_entry = read_map(&sheets_map, sheet_id.as_str())?;
        let ooxml_id_raw = read_i64(&sheet_entry, FIELD_OOXML_ID)?;
        let raw_ooxml_id = u32::try_from(ooxml_id_raw)
            .map_err(|_| SheetsError::CorruptState(format!("invalid ooxml_id {ooxml_id_raw}")))?;
        let ooxml_id = if (MIN_OOXML_SHEET_ID..=MAX_OOXML_SHEET_ID).contains(&raw_ooxml_id)
            && !used_ooxml_ids.contains(&raw_ooxml_id)
        {
            raw_ooxml_id
        } else {
            let id_source = IdSource::new(derive_id_seed(0, sheet_id.as_str()));
            loop {
                let candidate = id_source
                    .next_in(u64::from(MIN_OOXML_SHEET_ID)..u64::from(MAX_OOXML_SHEET_ID))
                    as u32;
                if !used_ooxml_ids.contains(&candidate) {
                    break candidate;
                }
            }
        };
        used_ooxml_ids.insert(ooxml_id);

        let rel_id = RelId::parse(&read_string(&sheet_entry, FIELD_REL_ID)?)?;
        let sheet_path = PartPath::parse(&read_string(&sheet_entry, FIELD_PART_PATH)?)?;
        let sheet_ct = ContentType::parse(&read_string(&sheet_entry, FIELD_CONTENT_TYPE)?)?;
        let state = read_opt_string(&sheet_entry, FIELD_STATE).filter(|s| !s.is_empty());
        let is_worksheet = read_bool_or(&sheet_entry, FIELD_IS_WORKSHEET, true);

        let sheet_xml_bytes = export_sheet_xml(
            doc,
            &main_part,
            &sheet_entry,
            read_opt_map(&cells_root_map, sheet_id.as_str()).as_ref(),
            sheet_path.as_str(),
            is_worksheet,
            &mut cached_shared_strings,
        )?;

        let override_ct =
            (package.content_type_of(&sheet_path) != Some(&sheet_ct)).then_some(sheet_ct);
        package.write_part(sheet_path.clone(), sheet_xml_bytes, override_ct)?;

        wb_entries.push(WorkbookSheetEntry {
            ooxml_id,
            name: sheet_name,
            state,
            rel_id: rel_id.clone(),
        });
        required_wb_sheet_rels.push((rel_id, sheet_path, is_worksheet));
    }

    // Safety net for concurrent DeleteSheet across separate peers that deleted every sheet:
    // ECMA-376 requires at least one sheet in <sheets>. Synthesize one deterministic blank sheet.
    if wb_entries.is_empty() {
        let fallback_path = PartPath::parse("/xl/worksheets/sheet_fallback.xml")?;
        let fallback_ct = ContentType::parse(WORKSHEET_CONTENT_TYPE)?;
        let fallback_rel_id = allocate_fallback_rel_id(doc, &main_part)?;
        let fallback_xml = blank_worksheet_xml(strict_ooxml);

        let override_ct =
            (package.content_type_of(&fallback_path) != Some(&fallback_ct)).then_some(fallback_ct);
        package.write_part(
            fallback_path.clone(),
            fallback_xml.into_bytes(),
            override_ct,
        )?;

        wb_entries.push(WorkbookSheetEntry {
            ooxml_id: MIN_OOXML_SHEET_ID,
            name: SheetName::parse("Sheet1")?,
            state: None,
            rel_id: fallback_rel_id.clone(),
        });
        required_wb_sheet_rels.push((fallback_rel_id, fallback_path, true));
    }

    // 3. Export workbook.xml (verbatim if <sheets> list unchanged, surgically rewritten otherwise).
    let wb_guard = RawGuard::from_parts(XmlFragment::new(wb_raw), wb_sheets_hash);
    let wb_emitted = wb_guard.try_emit(&canonical_workbook_sheets_bytes(&wb_entries), || {
        let rewritten =
            rewrite_workbook_sheets(wb_guard.raw().as_str(), &wb_entries, main_part.as_str())?;
        Ok::<XmlFragment, SheetsError>(XmlFragment::new(rewritten))
    })?;
    let main_override = (package.content_type_of(&main_part) != Some(&main_ct)).then_some(main_ct);
    package.write_part(main_part.clone(), wb_emitted.into_bytes(), main_override)?;

    // 4. Identify stale calcChain parts to drop ONLY when formulas were modified.
    let dropped_part_keys: HashSet<String> = if formulas_dirty {
        collect_calc_chain_part_keys(doc, &main_part)
    } else {
        HashSet::new()
    };

    // 5. Export non-sheet XML parts in deterministic sorted key order.
    let parts_map = doc.get_map(OPC_PARTS_CONTAINER);
    let mut part_keys: Vec<String> = parts_map.keys().map(|k| k.to_string()).collect();
    part_keys.sort();
    for key in part_keys {
        let Some(entry) = read_opt_map(&parts_map, &key) else {
            continue;
        };
        let path = PartPath::parse(&key)?;
        if dropped_part_keys.contains(&path.opc_key()) {
            continue;
        }
        let raw = read_string(&entry, FIELD_RAW)?;
        let ct = ContentType::parse(&read_string(&entry, FIELD_CONTENT_TYPE)?)?;
        let override_ct = (package.content_type_of(&path) != Some(&ct)).then_some(ct);
        package.write_part(path, raw.into_bytes(), override_ct)?;
    }

    // 6. Materialize offloaded binary assets via AssetStore (verifies SHA-256 + byte_len).
    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let mut asset_keys: Vec<String> = assets_map.keys().map(|k| k.to_string()).collect();
    asset_keys.sort();
    for key in asset_keys {
        let path = PartPath::parse(&key)?;
        let desc_json = read_string(&assets_map, &key)?;
        let desc: AssetDescriptor = serde_json::from_str(&desc_json).map_err(|err| {
            SheetsError::CorruptState(format!("invalid asset descriptor for `{key}`: {err}"))
        })?;
        materialize_binary_part(&mut package, path, &desc, assets)?;
    }

    // 7. Export .rels parts (grouped case-insensitively per ECMA-376, verbatim if clean,
    // re-serialized if modified; prune dangling internal targets).
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let mut rels_keys: Vec<String> = rels_map.keys().map(|k| k.to_string()).collect();
    rels_keys.sort();
    let mut rels_groups: BTreeMap<String, Vec<(PartPath, String)>> = BTreeMap::new();
    for key in rels_keys {
        let path = PartPath::parse(&key)?;
        rels_groups
            .entry(path.opc_key())
            .or_default()
            .push((path, key));
    }

    let wb_rels_path = main_part.rels_part_path();
    let wb_rels_key = wb_rels_path.opc_key();
    let rels_ct = ContentType::relationships();
    let mut wrote_wb_rels = false;

    for (group_key, group) in rels_groups {
        let (rels_path, primary_key) = &group[0];
        let Some(source) = rels_path.rels_source() else {
            return Err(SheetsError::CorruptState(format!(
                "invalid rels path `{primary_key}`"
            )));
        };
        if let RelSource::Part(ref owner) = source
            && !package.has_part(owner)
        {
            continue;
        }

        let mut merged_by_id: BTreeMap<RelId, Relationship> = BTreeMap::new();
        let mut raw_guard_candidate: Option<(String, String)> = None;
        for (_, key) in &group {
            let Some(entry) = read_opt_map(&rels_map, key) else {
                continue;
            };
            if group.len() == 1
                && let (Some(raw), Some(hash_str)) = (
                    read_opt_string(&entry, FIELD_RAW),
                    read_opt_string(&entry, FIELD_CANONICAL_HASH),
                )
            {
                raw_guard_candidate = Some((raw, hash_str));
            }
            for rel in read_rels_entries(&entry)? {
                merged_by_id.insert(rel.id.clone(), rel);
            }
        }

        if group_key == wb_rels_key {
            wrote_wb_rels = true;
            ensure_sheet_relationships(
                &mut merged_by_id,
                &source,
                &required_wb_sheet_rels,
                strict_ooxml,
            )?;
        }

        let live_entries: Vec<Relationship> = merged_by_id
            .into_values()
            .filter(|rel| match &rel.target {
                RelationshipTarget::External(_) => true,
                RelationshipTarget::Internal(target) => source
                    .resolve_target(target)
                    .is_ok_and(|resolved| package.has_part(&resolved)),
            })
            .collect();

        let bytes = match raw_guard_candidate {
            Some((raw, hash_str)) => {
                let guard =
                    RawGuard::from_parts(XmlFragment::new(raw), Sha256Hex::parse(&hash_str)?);
                guard
                    .emit(&canonical_rels_bytes(&live_entries), || {
                        serialize_relationships(source.clone(), &live_entries)
                    })
                    .into_bytes()
            }
            None => serialize_relationships(source, &live_entries).into_bytes(),
        };

        let override_ct =
            (package.content_type_of(rels_path) != Some(&rels_ct)).then_some(rels_ct.clone());
        package.write_part(rels_path.clone(), bytes, override_ct)?;
    }

    if !wrote_wb_rels && !required_wb_sheet_rels.is_empty() {
        let source = RelSource::Part(main_part);
        let mut merged_by_id: BTreeMap<RelId, Relationship> = BTreeMap::new();
        ensure_sheet_relationships(
            &mut merged_by_id,
            &source,
            &required_wb_sheet_rels,
            strict_ooxml,
        )?;
        let live_entries: Vec<Relationship> = merged_by_id.into_values().collect();
        let bytes = serialize_relationships(source, &live_entries).into_bytes();
        let override_ct =
            (package.content_type_of(&wb_rels_path) != Some(&rels_ct)).then_some(rels_ct);
        package.write_part(wb_rels_path, bytes, override_ct)?;
    }

    // 8. Remove any [Content_Types].xml overrides whose parts were deleted (deleted sheets / dropped calcChain).
    let dangling_overrides: Vec<PartPath> = package
        .content_types()
        .overrides()
        .filter(|(part, _)| !package.has_part(part))
        .map(|(part, _)| part.clone())
        .collect();
    for part in dangling_overrides {
        package.content_types_mut().remove_override(&part);
    }

    Ok(package.save()?)
}

fn export_sheet_xml(
    doc: &LoroDoc,
    main_part: &PartPath,
    sheet_entry: &loro::LoroMap,
    sheet_cells_map: Option<&loro::LoroMap>,
    part_label: &str,
    is_worksheet: bool,
    cached_shared_strings: &mut Option<Vec<String>>,
) -> Result<Vec<u8>, SheetsError> {
    let raw_xml = read_string(sheet_entry, FIELD_RAW_XML)?;
    if !is_worksheet {
        return Ok(raw_xml.into_bytes());
    }

    let sheet_hash = Sha256Hex::parse(&read_string(sheet_entry, FIELD_CANONICAL_HASH)?)?;
    let current_cells = read_sheet_cells(sheet_cells_map)?;
    let sheet_guard = RawGuard::from_parts(XmlFragment::new(raw_xml), sheet_hash);

    let emitted = sheet_guard.try_emit(&canonical_sheet_cells_bytes(&current_cells), || {
        let shared_strings = match cached_shared_strings {
            Some(existing) => existing.as_slice(),
            None => {
                let loaded = load_shared_strings_from_doc(doc, main_part)?;
                cached_shared_strings.insert(loaded).as_slice()
            }
        };
        let rewritten = rewrite_worksheet_xml(
            sheet_guard.raw().as_str(),
            shared_strings,
            &current_cells,
            part_label,
        )?;
        Ok::<XmlFragment, SheetsError>(XmlFragment::new(rewritten))
    })?;

    Ok(emitted.into_bytes())
}

fn load_shared_strings_from_doc(
    doc: &LoroDoc,
    main_part: &PartPath,
) -> Result<Vec<String>, SheetsError> {
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let wb_rels_path = main_part.rels_part_path();
    let Some(wb_rels_key) = find_opc_map_key(&rels_map, &wb_rels_path) else {
        return Ok(Vec::new());
    };
    let Some(wb_rels_entry) = read_opt_map(&rels_map, &wb_rels_key) else {
        return Ok(Vec::new());
    };
    let entries = read_rels_entries(&wb_rels_entry)?;
    let source = RelSource::Part(main_part.clone());
    let Some(rel) = entries
        .iter()
        .find(|r| is_shared_strings_rel_type(r.rel_type.as_str()))
    else {
        return Ok(Vec::new());
    };
    let RelationshipTarget::Internal(ref target) = rel.target else {
        return Ok(Vec::new());
    };
    let Ok(resolved) = source.resolve_target(target) else {
        return Ok(Vec::new());
    };
    let parts_map = doc.get_map(OPC_PARTS_CONTAINER);
    let Some(part_key) = find_opc_map_key(&parts_map, &resolved) else {
        return Ok(Vec::new());
    };
    let Some(part_entry) = read_opt_map(&parts_map, &part_key) else {
        return Ok(Vec::new());
    };
    let raw = read_string(&part_entry, FIELD_RAW)?;
    parse_shared_strings(&raw, &part_key)
}

pub(crate) fn collect_calc_chain_part_keys(doc: &LoroDoc, main_part: &PartPath) -> HashSet<String> {
    let mut keys = HashSet::new();
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let wb_rels_path = main_part.rels_part_path();
    let Some(wb_rels_key) = find_opc_map_key(&rels_map, &wb_rels_path) else {
        return keys;
    };
    let Some(wb_rels_entry) = read_opt_map(&rels_map, &wb_rels_key) else {
        return keys;
    };
    let Ok(entries) = read_rels_entries(&wb_rels_entry) else {
        return keys;
    };
    let source = RelSource::Part(main_part.clone());
    for rel in entries {
        if is_calc_chain_rel_type(rel.rel_type.as_str())
            && let RelationshipTarget::Internal(ref target) = rel.target
            && let Ok(resolved) = source.resolve_target(target)
        {
            keys.insert(resolved.opc_key());
        }
    }
    keys
}

fn ensure_sheet_relationships(
    merged_by_id: &mut BTreeMap<RelId, Relationship>,
    source: &RelSource,
    required: &[(RelId, PartPath, bool)],
    strict_ooxml: bool,
) -> Result<(), SheetsError> {
    let ws_rel_type = RelType::parse(if strict_ooxml {
        WORKSHEET_REL_TYPE_STRICT
    } else {
        WORKSHEET_REL_TYPE
    })?;
    for (rel_id, path, is_worksheet) in required {
        if !merged_by_id.contains_key(rel_id) && *is_worksheet {
            merged_by_id.insert(
                rel_id.clone(),
                Relationship {
                    id: rel_id.clone(),
                    rel_type: ws_rel_type.clone(),
                    target: RelationshipTarget::Internal(source.relative_target(path)),
                },
            );
        }
    }
    Ok(())
}

fn allocate_fallback_rel_id(doc: &LoroDoc, main_part: &PartPath) -> Result<RelId, SheetsError> {
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let wb_rels_path = main_part.rels_part_path();
    let mut existing: HashSet<RelId> = HashSet::new();
    if let Some(key) = find_opc_map_key(&rels_map, &wb_rels_path)
        && let Some(entry) = read_opt_map(&rels_map, &key)
        && let Ok(rels) = read_rels_entries(&entry)
    {
        for rel in rels {
            existing.insert(rel.id);
        }
    }
    let id_source = IdSource::new(derive_id_seed(0, "fallback_sheet_1"));
    loop {
        let candidate = id_source.next_rel_id();
        if !existing.contains(&candidate) {
            return Ok(candidate);
        }
    }
}

fn serialize_relationships(source: RelSource, entries: &[Relationship]) -> XmlFragment {
    let mut rels = Relationships::empty(source);
    for rel in entries {
        let _ = rels.insert(rel.clone());
    }
    XmlFragment::from_utf8(rels.to_bytes()).expect("Relationships::to_bytes is always valid UTF-8")
}
