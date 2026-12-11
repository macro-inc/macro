//! Pure, zero-I/O [`loro::LoroDoc`] → `.docx` export pipeline with `RawGuard` passthrough.

use std::collections::{BTreeMap, HashMap, HashSet};

use loro::LoroDoc;
use opc_core::{
    AssetDescriptor, AssetStore, ContentType, IdSource, OpcPackage, PartPath, RawGuard, RelId,
    RelSource, RelType, Relationship, RelationshipTarget, Relationships, Sha256Hex, XmlFragment,
    materialize_binary_part,
};

use crate::error::WordError;
use crate::schema::{
    BLOCKS_CONTAINER, BlockSnapshot, FIELD_BODY_PREFIX, FIELD_BODY_SUFFIX, FIELD_CANONICAL_HASH,
    FIELD_CONTENT_TYPE, FIELD_DOCUMENT_CANONICAL_HASH, FIELD_DOCUMENT_CONTENT_TYPE,
    FIELD_DOCUMENT_RAW, FIELD_LEADING_TRIVIA, FIELD_P_PR_TEMPLATE, FIELD_R_PR_TEMPLATE, FIELD_RAW,
    FIELD_RAW_XML, FIELD_REL_PREFIX, FIELD_STRICT_OOXML, FIELD_WML_PREFIX, META_CONTAINER,
    OPC_ASSETS_CONTAINER, OPC_PARTS_CONTAINER, OPC_RELS_CONTAINER, OPC_TYPES_CONTAINER,
    canonical_document_bytes, canonical_rels_bytes, derive_id_seed, find_opc_map_key,
    live_block_ids, read_block_snapshot, read_main_part, read_map, read_opt_bool, read_opt_map,
    read_opt_string, read_rels_entries, read_string,
};
use crate::types::{
    HYPERLINK_REL_TYPE, HYPERLINK_REL_TYPE_STRICT, STYLES_REL_TYPE, STYLES_REL_TYPE_STRICT,
};
use crate::xml_ops::{SerializeCtx, StylesIndex, serialize_block_xml};

/// Exports a [`LoroDoc`] back into valid `.docx` archive bytes.
///
/// Untouched documents emit the exact original `/word/document.xml` via document-level
/// [`RawGuard`]. When specific blocks are edited, inserted, deleted, or reordered, every
/// untouched block is still emitted verbatim via its per-block [`RawGuard`] while only dirty
/// or newly inserted blocks are re-serialized. All binary parts are materialized via
/// [`AssetStore`] with SHA-256 and byte-length verification.
pub fn export_docx(doc: &LoroDoc, assets: &dyn AssetStore) -> Result<Vec<u8>, WordError> {
    let mut package = OpcPackage::new();

    // 1. Seed [Content_Types].xml first so unmodified parts never mark it dirty.
    let types_map = doc.get_map(OPC_TYPES_CONTAINER);
    let raw_ct = read_string(&types_map, FIELD_RAW)?;
    package.write_part(PartPath::content_types(), raw_ct.into_bytes(), None)?;

    let meta_map = doc.get_map(META_CONTAINER);
    let main_part = read_main_part(doc)?;
    let main_ct = ContentType::parse(&read_string(&meta_map, FIELD_DOCUMENT_CONTENT_TYPE)?)?;
    let parts_map = doc.get_map(OPC_PARTS_CONTAINER);
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let doc_rels_path = main_part.rels_part_path();
    let styles_index = load_styles_index_from_crdt(&main_part, &parts_map, &rels_map)?;

    let shell = DocumentShell {
        body_prefix: read_string(&meta_map, FIELD_BODY_PREFIX)?,
        body_suffix: read_string(&meta_map, FIELD_BODY_SUFFIX)?,
        wml_prefix: read_opt_string(&meta_map, FIELD_WML_PREFIX).unwrap_or_else(|| "w".to_owned()),
        rel_prefix: read_opt_string(&meta_map, FIELD_REL_PREFIX).unwrap_or_else(|| "r".to_owned()),
        strict_ooxml: read_opt_bool(&meta_map, FIELD_STRICT_OOXML).unwrap_or(false),
        styles: styles_index,
    };

    // 2. Read live blocks in CRDT order.
    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    let live_ids = live_block_ids(doc)?;
    let mut snapshots: Vec<BlockSnapshot> = Vec::with_capacity(live_ids.len());
    for block_id in &live_ids {
        let entry = read_map(&blocks_map, block_id.as_str())?;
        snapshots.push(read_block_snapshot(block_id, &entry)?);
    }

    // 3. Emit document.xml: verbatim if document-level RawGuard is clean, otherwise assemble
    // body_prefix + (verbatim untouched blocks / serialized dirty blocks) + body_suffix.
    let mut extra_doc_rels: Vec<Relationship> = Vec::new();

    let document_bytes = match (
        read_opt_string(&meta_map, FIELD_DOCUMENT_RAW),
        read_opt_string(&meta_map, FIELD_DOCUMENT_CANONICAL_HASH),
    ) {
        (Some(raw_doc), Some(hash_str)) => {
            let doc_guard =
                RawGuard::from_parts(XmlFragment::new(raw_doc), Sha256Hex::parse(&hash_str)?);
            let current_canon = canonical_document_bytes(&snapshots);
            if !doc_guard.is_dirty(&current_canon) {
                doc_guard.raw().as_str().as_bytes().to_vec()
            } else {
                assemble_document_xml(
                    &shell,
                    &blocks_map,
                    &snapshots,
                    &rels_map,
                    &doc_rels_path,
                    &mut extra_doc_rels,
                )?
            }
        }
        _ => assemble_document_xml(
            &shell,
            &blocks_map,
            &snapshots,
            &rels_map,
            &doc_rels_path,
            &mut extra_doc_rels,
        )?,
    };

    let main_override = (package.content_type_of(&main_part) != Some(&main_ct)).then_some(main_ct);
    package.write_part(main_part.clone(), document_bytes, main_override)?;

    // 4. Export untouched non-document XML parts in deterministic sorted key order.
    let mut part_keys: Vec<String> = parts_map.keys().map(|k| k.to_string()).collect();
    part_keys.sort();
    for key in part_keys {
        let Some(entry) = read_opt_map(&parts_map, &key) else {
            continue;
        };
        let path = PartPath::parse(&key)?;
        let raw = read_string(&entry, FIELD_RAW)?;
        let ct = ContentType::parse(&read_string(&entry, FIELD_CONTENT_TYPE)?)?;
        let override_ct = (package.content_type_of(&path) != Some(&ct)).then_some(ct);
        package.write_part(path, raw.into_bytes(), override_ct)?;
    }

    // 5. Materialize offloaded binary assets via AssetStore (verifies SHA-256 + byte_len).
    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let mut asset_keys: Vec<String> = assets_map.keys().map(|k| k.to_string()).collect();
    asset_keys.sort();
    for key in asset_keys {
        let path = PartPath::parse(&key)?;
        let desc_json = read_string(&assets_map, &key)?;
        let desc: AssetDescriptor = serde_json::from_str(&desc_json).map_err(|err| {
            WordError::CorruptState(format!("invalid asset descriptor for `{key}`: {err}"))
        })?;
        materialize_binary_part(&mut package, path, &desc, assets)?;
    }

    // 6. Export .rels parts (grouped case-insensitively per ECMA-376, verbatim if clean,
    // re-serialized if modified; prune dangling internal targets).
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

    if !extra_doc_rels.is_empty() && !rels_groups.contains_key(&doc_rels_path.opc_key()) {
        rels_groups
            .entry(doc_rels_path.opc_key())
            .or_default()
            .push((doc_rels_path.clone(), doc_rels_path.as_str().to_owned()));
    }

    let rels_ct = ContentType::relationships();
    let doc_rels_opc_key = doc_rels_path.opc_key();

    for (opc_key, group) in rels_groups {
        let (rels_path, primary_key) = &group[0];
        let Some(source) = rels_path.rels_source() else {
            return Err(WordError::CorruptState(format!(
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

        if opc_key == doc_rels_opc_key {
            for rel in &extra_doc_rels {
                merged_by_id
                    .entry(rel.id.clone())
                    .or_insert_with(|| rel.clone());
            }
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

    // 7. Remove any [Content_Types].xml overrides whose parts are absent.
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

struct DocumentShell {
    body_prefix: String,
    body_suffix: String,
    wml_prefix: String,
    rel_prefix: String,
    strict_ooxml: bool,
    styles: Option<StylesIndex>,
}

fn load_styles_index_from_crdt(
    main_part: &PartPath,
    parts_map: &loro::LoroMap,
    rels_map: &loro::LoroMap,
) -> Result<Option<StylesIndex>, WordError> {
    let doc_rels_path = main_part.rels_part_path();
    let Some(rels_key) = find_opc_map_key(rels_map, &doc_rels_path) else {
        return Ok(None);
    };
    let Some(rels_entry) = read_opt_map(rels_map, &rels_key) else {
        return Ok(None);
    };
    let source = RelSource::Part(main_part.clone());
    let styles_path = read_rels_entries(&rels_entry)?.into_iter().find_map(|rel| {
        if rel.rel_type.as_str() != STYLES_REL_TYPE
            && rel.rel_type.as_str() != STYLES_REL_TYPE_STRICT
        {
            return None;
        }
        match rel.target {
            RelationshipTarget::Internal(target) => source.resolve_target(&target).ok(),
            RelationshipTarget::External(_) => None,
        }
    });
    let Some(styles_path) = styles_path else {
        return Ok(None);
    };
    let Some(part_key) = find_opc_map_key(parts_map, &styles_path) else {
        return Ok(None);
    };
    let Some(part_entry) = read_opt_map(parts_map, &part_key) else {
        return Ok(None);
    };
    let raw_xml = read_string(&part_entry, FIELD_RAW)?;
    Ok(Some(StylesIndex::parse(&raw_xml, styles_path.as_str())?))
}

fn assemble_document_xml(
    shell: &DocumentShell,
    blocks_map: &loro::LoroMap,
    snapshots: &[BlockSnapshot],
    rels_map: &loro::LoroMap,
    doc_rels_path: &PartPath,
    extra_doc_rels: &mut Vec<Relationship>,
) -> Result<Vec<u8>, WordError> {
    let mut existing_url_to_rid: HashMap<String, RelId> = HashMap::new();
    let mut used_rids: HashSet<RelId> = HashSet::new();

    if let Some(key) = find_opc_map_key(rels_map, doc_rels_path)
        && let Some(rels_entry) = read_opt_map(rels_map, &key)
    {
        for rel in read_rels_entries(&rels_entry)? {
            used_rids.insert(rel.id.clone());
            if (rel.rel_type.as_str() == HYPERLINK_REL_TYPE
                || rel.rel_type.as_str() == HYPERLINK_REL_TYPE_STRICT)
                && let RelationshipTarget::External(url) = rel.target
            {
                existing_url_to_rid.entry(url).or_insert(rel.id);
            }
        }
    }

    let hyperlink_rel_type = RelType::parse(if shell.strict_ooxml {
        HYPERLINK_REL_TYPE_STRICT
    } else {
        HYPERLINK_REL_TYPE
    })?;
    let mut out = String::with_capacity(
        shell.body_prefix.len() + shell.body_suffix.len() + snapshots.len() * 128,
    );
    out.push_str(&shell.body_prefix);

    for snapshot in snapshots {
        let entry = read_map(blocks_map, snapshot.block_id.as_str())?;
        if let Some(trivia) = read_opt_string(&entry, FIELD_LEADING_TRIVIA) {
            out.push_str(&trivia);
        }

        let block_xml = match (
            read_opt_string(&entry, FIELD_RAW_XML),
            read_opt_string(&entry, FIELD_CANONICAL_HASH),
        ) {
            (Some(raw_xml), Some(hash_str)) => {
                let guard =
                    RawGuard::from_parts(XmlFragment::new(raw_xml), Sha256Hex::parse(&hash_str)?);
                let canon = snapshot.canonical_bytes();
                if !guard.is_dirty(&canon) {
                    guard.raw().as_str().to_owned()
                } else {
                    let p_pr_tpl = read_opt_string(&entry, FIELD_P_PR_TEMPLATE);
                    let r_pr_tpl = read_opt_string(&entry, FIELD_R_PR_TEMPLATE);
                    let ser_ctx = SerializeCtx {
                        wml_prefix: &shell.wml_prefix,
                        rel_prefix: &shell.rel_prefix,
                        strict_ooxml: shell.strict_ooxml,
                        styles: shell.styles.as_ref(),
                        p_pr_template: p_pr_tpl.as_deref(),
                        r_pr_template: r_pr_tpl.as_deref(),
                    };
                    serialize_block_xml(snapshot, &ser_ctx, |url| {
                        allocate_hyperlink_rel(
                            url,
                            &hyperlink_rel_type,
                            &mut existing_url_to_rid,
                            &mut used_rids,
                            extra_doc_rels,
                        )
                    })
                    .as_str()
                    .to_owned()
                }
            }
            _ => {
                let p_pr_tpl = read_opt_string(&entry, FIELD_P_PR_TEMPLATE);
                let r_pr_tpl = read_opt_string(&entry, FIELD_R_PR_TEMPLATE);
                let ser_ctx = SerializeCtx {
                    wml_prefix: &shell.wml_prefix,
                    rel_prefix: &shell.rel_prefix,
                    strict_ooxml: shell.strict_ooxml,
                    styles: shell.styles.as_ref(),
                    p_pr_template: p_pr_tpl.as_deref(),
                    r_pr_template: r_pr_tpl.as_deref(),
                };
                serialize_block_xml(snapshot, &ser_ctx, |url| {
                    allocate_hyperlink_rel(
                        url,
                        &hyperlink_rel_type,
                        &mut existing_url_to_rid,
                        &mut used_rids,
                        extra_doc_rels,
                    )
                })
                .as_str()
                .to_owned()
            }
        };

        out.push_str(&block_xml);
    }

    out.push_str(&shell.body_suffix);
    Ok(out.into_bytes())
}

fn allocate_hyperlink_rel(
    url: &str,
    rel_type: &RelType,
    existing_url_to_rid: &mut HashMap<String, RelId>,
    used_rids: &mut HashSet<RelId>,
    extra_doc_rels: &mut Vec<Relationship>,
) -> RelId {
    if let Some(existing) = existing_url_to_rid.get(url) {
        return existing.clone();
    }
    let id_source = IdSource::new(derive_id_seed(url));
    let new_rid = loop {
        let candidate = id_source.next_rel_id();
        if used_rids.insert(candidate.clone()) {
            break candidate;
        }
    };
    existing_url_to_rid.insert(url.to_owned(), new_rid.clone());
    extra_doc_rels.push(Relationship {
        id: new_rid.clone(),
        rel_type: rel_type.clone(),
        target: RelationshipTarget::External(url.to_owned()),
    });
    new_rid
}

fn serialize_relationships(source: RelSource, entries: &[Relationship]) -> XmlFragment {
    let mut rels = Relationships::empty(source);
    for rel in entries {
        let _ = rels.insert(rel.clone());
    }
    XmlFragment::from_utf8(rels.to_bytes()).expect("Relationships::to_bytes is always valid UTF-8")
}
