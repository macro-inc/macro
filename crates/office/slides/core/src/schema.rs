//! Canonical `pptx_engine::collab` Format 3 Loro schema constants, `slidesGuards` canonical
//! hashes, and shared lookup helpers for `slides_core` import, export, edit, and projection.

use std::collections::{BTreeMap, HashSet};

use loro::{LoroDoc, LoroMap, LoroValue, ValueOrContainer};
use opc_core::{OpcError, PartPath, Sha256Hex};
use pptx_engine::collab::order::sorted_by_key;
use pptx_engine::collab::text_body::PARAGRAPH_END;
use pptx_engine::collab::{
    Entries, FORMAT_VERSION as PPTX_FORMAT_VERSION, KEY_SEPARATOR, container,
};
use pptx_engine::opc::{
    PACKAGE_RELS_PART, Relationships, TargetMode, normalize_part_name, rel_type, rels_part_name,
    resolve_target,
};
use pptx_engine::xml::{NodeId, XmlDoc};

use crate::error::SlidesError;
use crate::project::ShapeTextProjection;
use crate::types::{ShapeId, SlideId, SlideOrderKey};

/// Canonical Slides room format version (`pptxMeta.format == "3"`).
pub const SCHEMA_VERSION: u32 = PPTX_FORMAT_VERSION;

/// Root `LoroMap` holding format metadata (`format = "3"`).
pub const META_CONTAINER: &str = container::META;

/// Root `LoroMap` holding XML/text parts (`PartPath -> UTF-8 XML`, never `b64:`).
pub const PARTS_CONTAINER: &str = container::PARTS;

/// Root `LoroMap` holding `[Content_Types].xml` entries (`default|ext`, `override|part`).
pub const TYPES_CONTAINER: &str = container::TYPES;

/// Root `LoroMap` holding relationship entries (`relsPart|rId -> <Relationship .../>`).
pub const RELS_CONTAINER: &str = container::RELS;

/// Root `LoroMap` holding slide id → presentation relationship id mappings.
pub const SLIDES_CONTAINER: &str = container::SLIDES;

/// Root `LoroMap` holding slide id → fractional ordering key mappings.
pub const SLIDE_ORDER_CONTAINER: &str = container::SLIDE_ORDER;

/// Root `LoroMap` holding `slidePart|shapeKey -> shape XML` fragments.
pub const SHAPES_CONTAINER: &str = container::SHAPES;

/// Root `LoroMap` holding `slidePart|shapeKey -> z-order fractional key` mappings.
pub const SHAPE_ORDER_CONTAINER: &str = container::SHAPE_ORDER;

/// Root `LoroMap` holding `slidePart|shapeKey|spId -> LoroMap { raw, hash, tag, head, t }`
/// character-mergeable rich-text bodies.
pub const TEXT_CONTAINER: &str = container::TEXT;

/// Root `LoroMap` holding offloaded binary asset descriptors (`PartPath -> AssetDescriptor` JSON).
pub const OPC_ASSETS_CONTAINER: &str = container::OPC_ASSETS;

/// Root `LoroMap` holding optional lossless `RawGuard` entries for unmodified XML parts
/// (`[Content_Types].xml`, `.rels`, `presentation.xml`, and slide parts).
pub const GUARDS_CONTAINER: &str = "slidesGuards";

// Keys inside `slidesGuards` entries.
pub(crate) const GUARD_KEY_TYPES: &str = "types";
pub(crate) const GUARD_KEY_MAIN: &str = "main";
pub(crate) const GUARD_PREFIX_RELS: &str = "rels|";
pub(crate) const GUARD_PREFIX_SLIDE: &str = "slide|";
pub(crate) const FIELD_RAW: &str = "raw";
pub(crate) const FIELD_HASH: &str = "hash";

const RELATIONSHIPS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// Returns `true` when `doc` carries the canonical Format 3 unified `.pptx` schema
/// (`pptxMeta.format == "3"`, non-empty `pptxParts`, and zero inline `b64:` entries).
pub fn is_unified_v3_slides_doc(doc: &LoroDoc) -> bool {
    pptx_engine::collab::loro::is_current(doc)
}

/// Maps a [`pptx_engine::Error`] into [`SlidesError`], preserving ZIP / missing-part / XML
/// classifications so `office_runtime` maps malformed inputs to HTTP 400.
pub(crate) fn map_pptx_error(err: pptx_engine::Error) -> SlidesError {
    match err {
        pptx_engine::Error::Zip(msg) => SlidesError::Opc(OpcError::Zip(msg.to_owned())),
        pptx_engine::Error::MissingPart(part) => SlidesError::Opc(OpcError::MissingPart(part)),
        pptx_engine::Error::Xml { part, message, .. } => SlidesError::Xml { part, message },
        other => SlidesError::CorruptState(other.to_string()),
    }
}

/// Converts a Loro error into [`SlidesError::Loro`].
pub(crate) fn loro_err(err: impl std::fmt::Display) -> SlidesError {
    SlidesError::Loro(err.to_string())
}

/// Derives a deterministic pseudo-random seed for `pptx_engine::Presentation`.
pub(crate) fn derive_seed(doc: &LoroDoc) -> u64 {
    let mut input = Vec::new();
    input.extend_from_slice(&doc.peer_id().to_le_bytes());
    let vv = format!("{:?}", doc.oplog_vv());
    input.extend_from_slice(vv.as_bytes());
    seed_from_bytes(&input)
}

/// Derives a deterministic seed scoped to a specific caller-chosen identifier (such as
/// `new_slide_id` in `DuplicateSlide`) so repeated runs of the same op allocate stable part names
/// while distinct slide ids stay collision-resistant across peers.
pub(crate) fn derive_id_seed(label: &str) -> u64 {
    seed_from_bytes(label.as_bytes())
}

fn seed_from_bytes(input: &[u8]) -> u64 {
    let digest = Sha256Hex::digest(input);
    let hex = digest.as_str();
    u64::from_str_radix(&hex[..16], 16).unwrap_or(1)
}

/// Resolved live slide metadata from Format 3 entries.
#[derive(Clone, Debug)]
pub(crate) struct LiveSlide {
    pub(crate) slide_id: SlideId,
    pub(crate) part_path: PartPath,
    pub(crate) order_key: SlideOrderKey,
}

/// Resolves the canonical main presentation [`PartPath`] from `pptxRels` (`/_rels/.rels`).
pub(crate) fn find_main_part(entries: &Entries) -> Result<PartPath, SlidesError> {
    for (_, xml) in rels_entries_for_part(entries, PACKAGE_RELS_PART) {
        if let Some((rtype, target, TargetMode::Internal)) = parse_relationship_xml(xml)
            && (rtype == rel_type::OFFICE_DOCUMENT || rtype == rel_type::OFFICE_DOCUMENT_STRICT)
        {
            let normalized = normalize_part_name(&target);
            let canonical = canonical_part_name(entries, &normalized).unwrap_or(&normalized);
            return Ok(PartPath::parse(canonical)?);
        }
    }
    if let Some(canonical) = canonical_part_name(entries, "/ppt/presentation.xml") {
        return Ok(PartPath::parse(canonical)?);
    }
    Err(SlidesError::CorruptState(
        "missing main presentation part in pptxRels/pptxParts".to_owned(),
    ))
}

/// Returns the canonical-cased part name stored in `pptxParts` (case-insensitive match).
pub(crate) fn canonical_part_name<'a>(entries: &'a Entries, target: &str) -> Option<&'a str> {
    let parts = entries.map(container::PARTS);
    if let Some((k, _)) = parts.get_key_value(target) {
        return Some(k.as_str());
    }
    parts
        .keys()
        .find(|k| k.eq_ignore_ascii_case(target))
        .map(String::as_str)
}

/// Returns all `(rId, <Relationship .../>)` entries in `pptxRels` belonging to `rels_part`
/// (matched case-insensitively per ECMA-376 OPC).
pub(crate) fn rels_entries_for_part<'a>(
    entries: &'a Entries,
    rels_part: &str,
) -> Vec<(&'a str, &'a str)> {
    let mut out = Vec::new();
    for (key, value) in entries.map(container::RELS) {
        if let Some((part, rid)) = key.rsplit_once(KEY_SEPARATOR)
            && part.eq_ignore_ascii_case(rels_part)
        {
            out.push((rid, value.as_str()));
        }
    }
    out.sort_unstable_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(b.1)));
    out
}

/// Parses a single `<Relationship .../>` XML element into `(Type, Target, TargetMode)`.
pub(crate) fn parse_relationship_xml(xml: &str) -> Option<(String, String, TargetMode)> {
    let wrapped = format!(r#"<Relationships xmlns="{RELATIONSHIPS_NS}">{xml}</Relationships>"#);
    let rels = Relationships::parse("/", wrapped.as_bytes()).ok()?;
    let rel = rels.iter().next()?;
    Some((rel.rel_type.clone(), rel.target.clone(), rel.mode))
}

/// Resolves all live slides in `pptxSlideOrder` order (`(order_key, slide_id)` tie-break).
pub(crate) fn live_slides(
    entries: &Entries,
    main_part: &PartPath,
) -> Result<Vec<LiveSlide>, SlidesError> {
    let pres_rels_part = rels_part_name(main_part.as_str());
    let mut rel_targets: BTreeMap<&str, PartPath> = BTreeMap::new();
    for (rid, xml) in rels_entries_for_part(entries, &pres_rels_part) {
        if let Some((_, target, TargetMode::Internal)) = parse_relationship_xml(xml) {
            let resolved = resolve_target(main_part.as_str(), &target);
            if let Some(canonical) = canonical_part_name(entries, &resolved)
                && let Ok(part_path) = PartPath::parse(canonical)
            {
                rel_targets.insert(rid, part_path);
            }
        }
    }

    let slides_map = entries.map(container::SLIDES);
    let order_map = entries.map(container::SLIDE_ORDER);

    let ordered_ids = sorted_by_key(order_map.iter().filter_map(|(id, key)| {
        let rid = slides_map.get(id)?;
        rel_targets
            .contains_key(rid.as_str())
            .then_some((id.as_str(), key.as_str()))
    }));

    let mut out = Vec::with_capacity(ordered_ids.len());
    for id_str in ordered_ids {
        let rid = &slides_map[id_str];
        let part_path = rel_targets[rid.as_str()].clone();
        let order_key_str = &order_map[id_str];
        let slide_id = SlideId::parse(id_str)?;
        let order_key = SlideOrderKey::parse(order_key_str)?;
        out.push(LiveSlide {
            slide_id,
            part_path,
            order_key,
        });
    }
    Ok(out)
}

/// Extracts ordered shape text projections for `slide_part` from Format 3 entries, skipping
/// `<mc:Fallback>` branches of `<mc:AlternateContent>`.
pub(crate) fn extract_slide_shapes(
    entries: &Entries,
    slide_part: &str,
) -> Result<Vec<ShapeTextProjection>, SlidesError> {
    let prefix = format!("{slide_part}{KEY_SEPARATOR}");
    let shapes_map = entries.map(container::SHAPES);
    let ordered_keys = sorted_by_key(
        entries
            .prefixed(container::SHAPE_ORDER, &prefix)
            .filter(|(key, _)| shapes_map.contains_key(*key)),
    );

    let mut seen_ids = HashSet::new();
    let mut out = Vec::new();
    for full_key in ordered_keys {
        let xml = &shapes_map[full_key];
        let Ok(doc) = XmlDoc::parse(xml.as_bytes(), full_key) else {
            continue;
        };
        let top_suffix = &full_key[prefix.len()..];
        collect_shapes(
            &doc,
            doc.root(),
            full_key,
            Some(top_suffix),
            entries,
            &mut seen_ids,
            &mut out,
        )?;
    }
    Ok(out)
}

fn collect_shapes(
    doc: &XmlDoc,
    node: NodeId,
    full_shape_key: &str,
    top_level_key: Option<&str>,
    entries: &Entries,
    seen_ids: &mut HashSet<String>,
    out: &mut Vec<ShapeTextProjection>,
) -> Result<(), SlidesError> {
    match doc.local(node) {
        "AlternateContent" => {
            if let Some(choice) = doc.children(node).find(|&c| doc.local(c) == "Choice") {
                for child in doc.children(choice) {
                    collect_shapes(doc, child, full_shape_key, None, entries, seen_ids, out)?;
                }
            }
        }
        "grpSp" => {
            for child in doc.children(node) {
                collect_shapes(doc, child, full_shape_key, None, entries, seen_ids, out)?;
            }
        }
        "sp" => {
            let Some(tx_body) = doc.children(node).find(|&c| doc.local(c) == "txBody") else {
                return Ok(());
            };
            let c_nv_pr = doc
                .children(node)
                .find(|&c| doc.local(c) == "nvSpPr")
                .and_then(|nv| doc.children(nv).find(|&c| doc.local(c) == "cNvPr"));
            let name = c_nv_pr
                .and_then(|n| doc.attr(n, "name"))
                .unwrap_or("")
                .to_owned();
            let raw_id = top_level_key
                .map(str::to_owned)
                .or_else(|| c_nv_pr.and_then(|n| doc.attr(n, "id")).map(str::to_owned))
                .unwrap_or_else(|| format!("x{}", out.len()));
            let unique_id = disambiguate_shape_id(&raw_id, seen_ids);
            let shape_id = ShapeId::parse(&unique_id)?;
            let paragraphs = read_tx_body_paragraphs(doc, tx_body, full_shape_key, entries);
            out.push(ShapeTextProjection {
                shape_id,
                name,
                paragraphs,
            });
        }
        _ => {}
    }
    Ok(())
}

fn disambiguate_shape_id(base: &str, seen: &mut HashSet<String>) -> String {
    if seen.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut suffix = 2usize;
    loop {
        let candidate = format!("{base}~{suffix}");
        if seen.insert(candidate.clone()) {
            return candidate;
        }
        suffix += 1;
    }
}

fn read_tx_body_paragraphs(
    doc: &XmlDoc,
    tx_body: NodeId,
    full_shape_key: &str,
    entries: &Entries,
) -> Vec<String> {
    if let Some(item) = doc.attr(tx_body, "macroText") {
        let text_key = format!("{full_shape_key}{KEY_SEPARATOR}{item}");
        if let Some(entry) = entries.text(&text_key) {
            return paragraphs_from_text_chars(&entry.body.chars);
        }
        return vec![String::new()];
    }

    let mut paragraphs = Vec::new();
    for child in doc.children(tx_body) {
        if doc.local(child) != "p" {
            continue;
        }
        let mut buf = String::new();
        for item in doc.children(child) {
            match doc.local(item) {
                "r" | "fld" => {
                    if let Some(t) = doc.children(item).find(|&c| doc.local(c) == "t") {
                        buf.push_str(&doc.text(t));
                    }
                }
                "br" => buf.push('\u{b}'),
                _ => {}
            }
        }
        paragraphs.push(buf);
    }
    paragraphs
}

fn paragraphs_from_text_chars(chars: &[pptx_engine::collab::text_body::Char]) -> Vec<String> {
    if chars.is_empty() {
        return vec![String::new()];
    }
    let mut paragraphs = Vec::new();
    let mut current = String::new();
    let mut ended_with_break = false;
    for ch in chars {
        if ch.ch == PARAGRAPH_END {
            paragraphs.push(std::mem::take(&mut current));
            ended_with_break = true;
        } else {
            current.push(ch.ch);
            ended_with_break = false;
        }
    }
    if !ended_with_break {
        paragraphs.push(current);
    }
    paragraphs
}

/// Computes the canonical SHA-256 hash of `pptxTypes` for `[Content_Types].xml` `RawGuard`.
pub(crate) fn types_canonical_hash(entries: &Entries) -> Sha256Hex {
    let mut buf = Vec::new();
    for (k, v) in entries.map(container::TYPES) {
        push_len_prefixed(&mut buf, k.as_bytes());
        push_len_prefixed(&mut buf, v.as_bytes());
    }
    Sha256Hex::digest(&buf)
}

/// Computes the canonical SHA-256 hash of all `pptxRels` entries belonging to `rels_part`.
pub(crate) fn rels_canonical_hash(entries: &Entries, rels_part: &str) -> Sha256Hex {
    let mut buf = Vec::new();
    for (rid, xml) in rels_entries_for_part(entries, rels_part) {
        push_len_prefixed(&mut buf, rid.as_bytes());
        push_len_prefixed(&mut buf, xml.as_bytes());
    }
    Sha256Hex::digest(&buf)
}

/// Computes the canonical SHA-256 hash of the main presentation part frame, `pptxSlides`,
/// `pptxSlideOrder`, and main presentation relationships.
pub(crate) fn presentation_canonical_hash(entries: &Entries, main_part: &str) -> Sha256Hex {
    let mut buf = Vec::new();
    if let Some(frame) = entries.get(container::PARTS, main_part) {
        push_len_prefixed(&mut buf, frame.as_bytes());
    }
    push_len_prefixed(&mut buf, b"__slides__");
    for (k, v) in entries.map(container::SLIDES) {
        push_len_prefixed(&mut buf, k.as_bytes());
        push_len_prefixed(&mut buf, v.as_bytes());
    }
    push_len_prefixed(&mut buf, b"__order__");
    for (k, v) in entries.map(container::SLIDE_ORDER) {
        push_len_prefixed(&mut buf, k.as_bytes());
        push_len_prefixed(&mut buf, v.as_bytes());
    }
    push_len_prefixed(&mut buf, b"__rels__");
    for (rid, xml) in rels_entries_for_part(entries, &rels_part_name(main_part)) {
        push_len_prefixed(&mut buf, rid.as_bytes());
        push_len_prefixed(&mut buf, xml.as_bytes());
    }
    Sha256Hex::digest(&buf)
}

/// Computes the canonical SHA-256 hash of a slide part's frame, `pptxShapes`, `pptxShapeOrder`,
/// and `pptxText` entries.
pub(crate) fn slide_canonical_hash(entries: &Entries, slide_part: &str) -> Sha256Hex {
    let prefix = format!("{slide_part}{KEY_SEPARATOR}");
    let mut buf = Vec::new();
    if let Some(frame) = entries.get(container::PARTS, slide_part) {
        push_len_prefixed(&mut buf, frame.as_bytes());
    }
    push_len_prefixed(&mut buf, b"__shapes__");
    for (k, v) in entries.prefixed(container::SHAPES, &prefix) {
        push_len_prefixed(&mut buf, k.as_bytes());
        push_len_prefixed(&mut buf, v.as_bytes());
    }
    push_len_prefixed(&mut buf, b"__shape_order__");
    for (k, v) in entries.prefixed(container::SHAPE_ORDER, &prefix) {
        push_len_prefixed(&mut buf, k.as_bytes());
        push_len_prefixed(&mut buf, v.as_bytes());
    }
    push_len_prefixed(&mut buf, b"__texts__");
    for (k, entry) in entries
        .texts
        .range::<str, _>((
            std::ops::Bound::Included(prefix.as_str()),
            std::ops::Bound::Unbounded,
        ))
        .take_while(|(k, _)| k.starts_with(&prefix))
    {
        push_len_prefixed(&mut buf, k.as_bytes());
        push_len_prefixed(&mut buf, entry.raw.as_bytes());
        push_len_prefixed(&mut buf, entry.hash.as_bytes());
        push_len_prefixed(&mut buf, entry.body.canonical().as_bytes());
    }
    Sha256Hex::digest(&buf)
}

fn push_len_prefixed(buf: &mut Vec<u8>, bytes: &[u8]) {
    buf.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    buf.extend_from_slice(bytes);
}

/// Reads an optional nested [`LoroMap`] at `key`.
pub(crate) fn read_opt_map(map: &LoroMap, key: &str) -> Option<LoroMap> {
    match map.get(key) {
        Some(ValueOrContainer::Container(c)) => c.into_map().ok(),
        _ => None,
    }
}

/// Reads an optional UTF-8 string value at `key`.
pub(crate) fn read_opt_string(map: &LoroMap, key: &str) -> Option<String> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => Some(s.to_string()),
        _ => None,
    }
}
