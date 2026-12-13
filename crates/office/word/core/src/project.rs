//! Read-only projection types and projector over a canonical v3 WordprocessingML [`loro::LoroDoc`].

use std::collections::{BTreeMap, HashMap};

use docx_engine::collab::loro::read_state_with_assets;
use docx_engine::collab::{CollabState, KEY_SEPARATOR};
use docx_engine::edit::BlockRecord;
use docx_engine::model::content::{DeltaOp, OBJECT_CHAR, key as content_key};
use loro::LoroDoc;
use opc_core::{AssetDescriptor, PartPath};
use quick_xml::Reader;
use quick_xml::events::Event;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::WordError;
use crate::lexical::{LexicalBlock, LexicalDocument, LexicalTextRun};
use crate::schema::{
    GUARDS_CONTAINER, find_main_part, map_docx_error, parse_block_id, read_opt_string,
    sorted_top_level_blocks,
};
use crate::types::{BlockId, HeadingLevel, TextFormatMask};

const GUARD_PREFIX_CODE_LANG: &str = "codeLang|";

/// Read-only projection of a single top-level block paired with its stable [`BlockId`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordBlockProjection {
    /// Stable block identifier inside the CRDT document.
    pub block_id: BlockId,
    /// Unified Lexical block model.
    pub block: LexicalBlock,
}

/// Deterministic read-only projection of an entire Word / Markdown document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordProjection {
    /// Canonical OPC part path of the main document part (for example `/word/document.xml`).
    pub main_part: PartPath,
    /// Unified Lexical document projection shared with Markdown.
    pub lexical: LexicalDocument,
    /// Ordered blocks paired with their stable [`BlockId`]s.
    pub blocks: Vec<WordBlockProjection>,
    /// Offloaded binary assets sorted deterministically by canonical [`PartPath`].
    pub assets: Vec<(PartPath, AssetDescriptor)>,
}

impl WordProjection {
    /// Looks up a block projection by [`BlockId`].
    pub fn block(&self, block_id: &BlockId) -> Option<&WordBlockProjection> {
        self.blocks.iter().find(|b| &b.block_id == block_id)
    }

    /// Renders the projected document as CommonMark / GFM Markdown.
    pub fn to_markdown(&self) -> String {
        self.lexical.to_markdown()
    }

    /// Serializes the projected document as standard Lexical JSON compatible with
    /// `packages/lexical-core`.
    pub fn to_lexical_json(&self) -> Value {
        self.lexical.to_lexical_json()
    }

    /// Concatenates plain text across all non-empty blocks separated by newlines.
    pub fn plain_text(&self) -> String {
        self.lexical.plain_text()
    }
}

/// Projects a [`WordProjection`] from the canonical v3 CRDT state in `doc`.
pub fn project_word(doc: &LoroDoc) -> Result<WordProjection, WordError> {
    let state = read_state_with_assets(doc).map_err(map_docx_error)?;
    let main_part = find_main_part(&state.parts)?;

    let mut assets: Vec<(PartPath, AssetDescriptor)> = Vec::with_capacity(state.assets.len());
    for (key, desc) in &state.assets {
        assets.push((PartPath::parse(key)?, desc.clone()));
    }
    assets.sort_by(|(a, _), (b, _)| a.cmp(b));

    let main_rels = parse_rels_for_part(&state.rels, &main_part);
    let heading_styles = parse_heading_styles(&state, &main_rels);
    let ordered_nums = parse_ordered_numbering(&state, &main_rels);

    let mut children_by_parent: HashMap<&str, Vec<&BlockRecord>> = HashMap::new();
    for block in &state.blocks {
        children_by_parent
            .entry(block.p.as_str())
            .or_default()
            .push(block);
    }
    for kids in children_by_parent.values_mut() {
        kids.sort_by(|a, b| a.o.cmp(&b.o).then_with(|| a.id.as_str().cmp(b.id.as_str())));
    }

    let guards = doc.get_map(GUARDS_CONTAINER);
    let top_blocks = sorted_top_level_blocks(&state);
    let mut blocks = Vec::with_capacity(top_blocks.len());
    let mut lexical_blocks = Vec::with_capacity(top_blocks.len());

    for record in top_blocks {
        let block_id = parse_block_id(record.id.as_str())?;
        let code_lang = read_opt_string(
            &guards,
            &format!("{GUARD_PREFIX_CODE_LANG}{}", record.id.as_str()),
        );
        let lexical_block = project_block(
            record,
            &children_by_parent,
            &main_part,
            &main_rels,
            &heading_styles,
            &ordered_nums,
            &assets,
            code_lang,
        );
        lexical_blocks.push(lexical_block.clone());
        blocks.push(WordBlockProjection {
            block_id,
            block: lexical_block,
        });
    }

    Ok(WordProjection {
        main_part,
        lexical: LexicalDocument::new(lexical_blocks),
        blocks,
        assets,
    })
}

#[allow(clippy::too_many_arguments)]
fn project_block(
    record: &BlockRecord,
    children: &HashMap<&str, Vec<&BlockRecord>>,
    main_part: &PartPath,
    main_rels: &BTreeMap<String, RelEntry>,
    heading_styles: &HashMap<String, HeadingLevel>,
    ordered_nums: &HashMap<String, bool>,
    assets: &[(PartPath, AssetDescriptor)],
    code_lang: Option<String>,
) -> LexicalBlock {
    match record.k.as_str() {
        "p" => project_paragraph(
            record,
            main_part,
            main_rels,
            heading_styles,
            ordered_nums,
            assets,
            code_lang,
        ),
        "tbl" => {
            let mut rows = Vec::new();
            if let Some(tr_list) = children.get(record.id.as_str()) {
                for tr in tr_list {
                    if tr.k != "tr" {
                        continue;
                    }
                    let mut cells = Vec::new();
                    if let Some(tc_list) = children.get(tr.id.as_str()) {
                        for tc in tc_list {
                            if tc.k != "tc" {
                                continue;
                            }
                            cells.push(collect_descendant_text(tc, children));
                        }
                    }
                    rows.push(cells);
                }
            }
            LexicalBlock::Table { rows }
        }
        "sdt" => {
            let tag = extract_sdt_tag(&record.x).unwrap_or_else(|| "w:sdt".to_owned());
            let plain_text = collect_descendant_text(record, children);
            LexicalBlock::RawOpaque { tag, plain_text }
        }
        _ => {
            let tag = extract_first_element_tag(&record.x).unwrap_or_else(|| "w:p".to_owned());
            let plain_text = extract_xml_text(&record.x);
            LexicalBlock::RawOpaque { tag, plain_text }
        }
    }
}

fn project_paragraph(
    record: &BlockRecord,
    main_part: &PartPath,
    main_rels: &BTreeMap<String, RelEntry>,
    heading_styles: &HashMap<String, HeadingLevel>,
    ordered_nums: &HashMap<String, bool>,
    assets: &[(PartPath, AssetDescriptor)],
    code_lang: Option<String>,
) -> LexicalBlock {
    let p_props = parse_paragraph_props(&record.x);
    let (runs, image_info) = extract_runs_and_image(record.t.as_deref().unwrap_or(&[]), main_rels);
    let plain_text: String = runs.iter().map(|r| r.text.as_str()).collect();

    if let Some((rid, alt)) = image_info
        && plain_text.trim().is_empty()
        && let Some(rel) = main_rels.get(&rid)
        && let Ok(resolved) = main_part.resolve_relative(&rel.target)
        && let Some((_, desc)) = assets.iter().find(|(p, _)| p.eq_opc(&resolved))
    {
        return LexicalBlock::Image {
            asset: desc.clone(),
            alt,
        };
    }

    if p_props.has_bottom_border && plain_text.trim().is_empty() {
        return LexicalBlock::HorizontalRule;
    }

    if let Some(level) = p_props.outline_level.or_else(|| {
        p_props
            .style_id
            .as_deref()
            .and_then(|id| heading_from_style_id(id, heading_styles))
    }) {
        return LexicalBlock::Heading { level, runs };
    }

    if let Some((num_id, ilvl)) = p_props.num_pr {
        let ordered = ordered_nums.get(&num_id).copied().unwrap_or(false);
        let marker = if ordered {
            "1.".to_owned()
        } else {
            "-".to_owned()
        };
        return LexicalBlock::ListItem {
            ordered,
            indent: ilvl,
            marker,
            runs,
        };
    }

    if let Some(ref style) = p_props.style_id {
        if style.eq_ignore_ascii_case("Quote") || style.eq_ignore_ascii_case("IntenseQuote") {
            return LexicalBlock::Quote { runs };
        }
        if style.eq_ignore_ascii_case("Code") || style.eq_ignore_ascii_case("CodeBlock") {
            return LexicalBlock::CodeBlock {
                language: code_lang,
                code: plain_text,
            };
        }
    }

    LexicalBlock::Paragraph { runs }
}

fn collect_descendant_text(
    root: &BlockRecord,
    children: &HashMap<&str, Vec<&BlockRecord>>,
) -> String {
    let mut parts = Vec::new();
    collect_text_recursive(root, children, &mut parts);
    parts.join("\n")
}

fn collect_text_recursive(
    block: &BlockRecord,
    children: &HashMap<&str, Vec<&BlockRecord>>,
    out: &mut Vec<String>,
) {
    if block.k == "p" {
        let mut text = String::new();
        for op in block.t.iter().flatten() {
            if let DeltaOp::Insert { insert, attributes } = op {
                if attributes.contains_key(content_key::OBJ)
                    || attributes.contains_key(content_key::INSTR)
                {
                    continue;
                }
                for ch in insert.chars() {
                    if ch != OBJECT_CHAR {
                        text.push(ch);
                    }
                }
            }
        }
        if !text.is_empty() {
            out.push(text);
        }
        return;
    }
    if let Some(kids) = children.get(block.id.as_str()) {
        for kid in kids {
            collect_text_recursive(kid, children, out);
        }
    }
}

fn extract_runs_and_image(
    delta: &[DeltaOp],
    main_rels: &BTreeMap<String, RelEntry>,
) -> (Vec<LexicalTextRun>, Option<(String, String)>) {
    let mut runs: Vec<LexicalTextRun> = Vec::new();
    let mut image_info: Option<(String, String)> = None;

    for op in delta {
        let DeltaOp::Insert { insert, attributes } = op else {
            continue;
        };
        if let Some(mark_val) = attributes.get(content_key::MARK).and_then(Value::as_str) {
            if mark_val.contains("AlternateContent") {
                let choice_text = extract_mc_choice_text(mark_val);
                if !choice_text.is_empty() {
                    runs.push(LexicalTextRun::plain(choice_text));
                }
            }
            continue;
        }
        if let Some(obj_val) = attributes.get(content_key::OBJ).and_then(Value::as_str) {
            if image_info.is_none()
                && let Some((rid, alt)) = extract_image_from_drawing(obj_val)
            {
                image_info = Some((rid, alt));
                continue;
            }
            if obj_val.contains("AlternateContent") {
                let choice_text = extract_mc_choice_text(obj_val);
                if !choice_text.is_empty() {
                    runs.push(LexicalTextRun::plain(choice_text));
                }
            }
            continue;
        }
        if attributes.contains_key(content_key::INSTR) {
            continue;
        }
        let clean_text: String = insert.chars().filter(|&c| c != OBJECT_CHAR).collect();
        if clean_text.is_empty() {
            continue;
        }

        let format = format_from_attrs(attributes);
        let link_url = link_url_from_attrs(attributes, main_rels);
        if let Some(last) = runs.last_mut()
            && last.format == format
            && last.link_url == link_url
        {
            last.text.push_str(&clean_text);
        } else {
            runs.push(LexicalTextRun {
                text: clean_text,
                format,
                link_url,
            });
        }
    }

    (runs, image_info)
}

fn format_from_attrs(attrs: &BTreeMap<String, Value>) -> TextFormatMask {
    let mut mask = TextFormatMask::NONE;
    for (k, v) in attrs {
        let Some(xml) = v.as_str() else {
            continue;
        };
        let Some(prop_qname) = k.strip_prefix("r:") else {
            continue;
        };
        let local = prop_qname.rsplit_once(':').map_or(prop_qname, |(_, l)| l);
        match local {
            "b" if is_toggle_on(xml) => mask.insert(TextFormatMask::BOLD),
            "i" if is_toggle_on(xml) => mask.insert(TextFormatMask::ITALIC),
            "strike" | "dstrike" if is_toggle_on(xml) => mask.insert(TextFormatMask::STRIKETHROUGH),
            "u" if !xml.contains("val=\"none\"") && !xml.contains("val='none'") => {
                mask.insert(TextFormatMask::UNDERLINE)
            }
            "rFonts" if is_monospace_font(xml) => mask.insert(TextFormatMask::CODE),
            "rStyle" if xml.to_ascii_lowercase().contains("code") => {
                mask.insert(TextFormatMask::CODE)
            }
            "vertAlign" => {
                if xml.contains("subscript") {
                    mask.insert(TextFormatMask::SUBSCRIPT);
                } else if xml.contains("superscript") {
                    mask.insert(TextFormatMask::SUPERSCRIPT);
                }
            }
            _ => {}
        }
    }
    mask
}

fn is_toggle_on(xml: &str) -> bool {
    !(xml.contains("val=\"0\"")
        || xml.contains("val='0'")
        || xml.contains("val=\"false\"")
        || xml.contains("val='false'"))
}

fn is_monospace_font(xml: &str) -> bool {
    let lower = xml.to_ascii_lowercase();
    lower.contains("courier")
        || lower.contains("consolas")
        || lower.contains("menlo")
        || lower.contains("monaco")
        || lower.contains("monospace")
}

fn link_url_from_attrs(
    attrs: &BTreeMap<String, Value>,
    main_rels: &BTreeMap<String, RelEntry>,
) -> Option<String> {
    let raw = attrs.get(content_key::WRAP)?.as_str()?;
    let wrappers: Vec<Value> = serde_json::from_str(raw).ok()?;
    for entry in wrappers {
        let open = entry.as_array()?.first()?.as_str()?;
        if !open.contains("hyperlink") {
            continue;
        }
        if let Some(rid) = extract_attr_value(open, "id")
            && let Some(rel) = main_rels.get(&rid)
        {
            return Some(rel.target.clone());
        }
    }
    None
}

#[derive(Default)]
struct ParagraphProps {
    style_id: Option<String>,
    outline_level: Option<HeadingLevel>,
    num_pr: Option<(String, u8)>,
    has_bottom_border: bool,
}

fn parse_paragraph_props(p_pr_xml: &str) -> ParagraphProps {
    let mut props = ParagraphProps::default();
    if p_pr_xml.is_empty() {
        return props;
    }
    let mut reader = Reader::from_str(p_pr_xml);
    let mut in_num_pr = false;
    let mut in_p_bdr = false;
    let mut num_id: Option<String> = None;
    let mut ilvl: u8 = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let qname = e.name();
                let local = local_name(qname.as_ref());
                match local {
                    b"pStyle" => {
                        if let Some(val) = attr_val(e, b"val") {
                            props.style_id = Some(val);
                        }
                    }
                    b"outlineLvl" => {
                        if let Some(val) = attr_val(e, b"val")
                            && let Ok(n) = val.parse::<u8>()
                            && let Ok(lvl) = HeadingLevel::new(n.saturating_add(1))
                        {
                            props.outline_level = Some(lvl);
                        }
                    }
                    b"numPr" => in_num_pr = true,
                    b"numId" if in_num_pr => {
                        num_id = attr_val(e, b"val");
                    }
                    b"ilvl" if in_num_pr => {
                        if let Some(val) = attr_val(e, b"val") {
                            ilvl = val.parse::<u8>().unwrap_or(0);
                        }
                    }
                    b"pBdr" => in_p_bdr = true,
                    b"bottom" if in_p_bdr => {
                        let val = attr_val(e, b"val").unwrap_or_default();
                        if !val.is_empty()
                            && !val.eq_ignore_ascii_case("none")
                            && !val.eq_ignore_ascii_case("nil")
                        {
                            props.has_bottom_border = true;
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let qname = e.name();
                match local_name(qname.as_ref()) {
                    b"numPr" => in_num_pr = false,
                    b"pBdr" => in_p_bdr = false,
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    if let Some(id) = num_id
        && id != "0"
    {
        props.num_pr = Some((id, ilvl));
    }

    props
}

fn heading_from_style_id(
    style_id: &str,
    heading_styles: &HashMap<String, HeadingLevel>,
) -> Option<HeadingLevel> {
    if let Some(lvl) = heading_styles.get(style_id) {
        return Some(*lvl);
    }
    let lower = style_id.to_ascii_lowercase();
    let suffix = lower.strip_prefix("heading")?;
    let n: u8 = suffix.trim().parse().ok()?;
    HeadingLevel::new(n).ok()
}

#[derive(Clone, Debug)]
struct RelEntry {
    rel_type: String,
    target: String,
}

fn parse_rels_for_part(
    rels: &BTreeMap<String, String>,
    part: &PartPath,
) -> BTreeMap<String, RelEntry> {
    let rels_path = part.rels_part_path();
    let prefix = format!("{}{KEY_SEPARATOR}", rels_path.as_str());
    let mut out = BTreeMap::new();
    for (k, xml) in rels {
        let Some(rid) = k.strip_prefix(&prefix) else {
            continue;
        };
        let rel_type = extract_attr_value(xml, "Type").unwrap_or_default();
        let target = extract_attr_value(xml, "Target").unwrap_or_default();
        out.insert(rid.to_owned(), RelEntry { rel_type, target });
    }
    out
}

fn parse_heading_styles(
    state: &CollabState,
    main_rels: &BTreeMap<String, RelEntry>,
) -> HashMap<String, HeadingLevel> {
    let mut out = HashMap::new();
    let styles_xml = find_related_xml(state, main_rels, "styles", "/word/styles.xml");
    let Some(xml) = styles_xml else {
        return out;
    };
    let mut reader = Reader::from_str(xml);
    let mut current_style_id: Option<String> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let qname = e.name();
                match local_name(qname.as_ref()) {
                    b"style" => {
                        current_style_id = attr_val(e, b"styleId");
                    }
                    b"outlineLvl" => {
                        if let Some(ref style_id) = current_style_id
                            && let Some(val) = attr_val(e, b"val")
                            && let Ok(n) = val.parse::<u8>()
                            && let Ok(lvl) = HeadingLevel::new(n.saturating_add(1))
                        {
                            out.insert(style_id.clone(), lvl);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                if local_name(e.name().as_ref()) == b"style" {
                    current_style_id = None;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn parse_ordered_numbering(
    state: &CollabState,
    main_rels: &BTreeMap<String, RelEntry>,
) -> HashMap<String, bool> {
    let mut out = HashMap::new();
    let numbering_xml = find_related_xml(state, main_rels, "numbering", "/word/numbering.xml");
    let Some(xml) = numbering_xml else {
        return out;
    };
    let mut abstract_ordered: HashMap<String, bool> = HashMap::new();
    let mut reader = Reader::from_str(xml);
    let mut cur_abstract: Option<String> = None;
    let mut cur_num: Option<String> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let qname = e.name();
                match local_name(qname.as_ref()) {
                    b"abstractNum" => cur_abstract = attr_val(e, b"abstractNumId"),
                    b"numFmt" => {
                        if let Some(ref abs_id) = cur_abstract
                            && !abstract_ordered.contains_key(abs_id)
                            && let Some(fmt) = attr_val(e, b"val")
                        {
                            abstract_ordered.insert(
                                abs_id.clone(),
                                !fmt.eq_ignore_ascii_case("bullet")
                                    && !fmt.eq_ignore_ascii_case("none"),
                            );
                        }
                    }
                    b"num" => cur_num = attr_val(e, b"numId"),
                    b"abstractNumId" => {
                        if let Some(ref num_id) = cur_num
                            && let Some(abs_id) = attr_val(e, b"val")
                            && let Some(&ordered) = abstract_ordered.get(&abs_id)
                        {
                            out.insert(num_id.clone(), ordered);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let qname = e.name();
                match local_name(qname.as_ref()) {
                    b"abstractNum" => cur_abstract = None,
                    b"num" => cur_num = None,
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn find_related_xml<'a>(
    state: &'a CollabState,
    main_rels: &BTreeMap<String, RelEntry>,
    rel_suffix: &str,
    default_part: &str,
) -> Option<&'a str> {
    for rel in main_rels.values() {
        if rel.rel_type.rsplit('/').next() == Some(rel_suffix) {
            let target = if rel.target.starts_with('/') {
                rel.target.clone()
            } else {
                format!("/word/{}", rel.target.trim_start_matches("./"))
            };
            if let Some(xml) = state.parts.get(&target) {
                return Some(xml.as_str());
            }
        }
    }
    state.parts.get(default_part).map(String::as_str)
}

fn extract_image_from_drawing(xml: &str) -> Option<(String, String)> {
    let mut reader = Reader::from_str(xml);
    let mut rid: Option<String> = None;
    let mut alt: Option<String> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let qname = e.name();
                match local_name(qname.as_ref()) {
                    b"blip" => {
                        if rid.is_none() {
                            rid = attr_val(e, b"embed").or_else(|| attr_val(e, b"link"));
                        }
                    }
                    b"docPr" | b"cNvPr" => {
                        if alt.is_none() {
                            alt = attr_val(e, b"descr")
                                .filter(|s| !s.trim().is_empty())
                                .or_else(|| attr_val(e, b"name").filter(|s| !s.trim().is_empty()));
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    Some((rid?, alt.unwrap_or_default()))
}

fn extract_sdt_tag(props_json: &str) -> Option<String> {
    let pair: Vec<String> = serde_json::from_str(props_json).ok()?;
    extract_first_element_tag(pair.first()?)
}

fn extract_first_element_tag(xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                return String::from_utf8(e.name().as_ref().to_vec()).ok();
            }
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
    }
}

fn extract_mc_choice_text(xml: &str) -> String {
    let mut reader = Reader::from_str(xml);
    let mut in_fallback: usize = 0;
    let mut in_text: usize = 0;
    let mut out = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let qname = e.name();
                match local_name(qname.as_ref()) {
                    b"Fallback" => in_fallback += 1,
                    b"t" if in_fallback == 0 => in_text += 1,
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let qname = e.name();
                match local_name(qname.as_ref()) {
                    b"Fallback" => in_fallback = in_fallback.saturating_sub(1),
                    b"t" if in_fallback == 0 => in_text = in_text.saturating_sub(1),
                    _ => {}
                }
            }
            Ok(Event::Text(e)) if in_fallback == 0 && in_text > 0 => {
                if let Ok(decoded) = e.decode() {
                    out.push_str(&decoded);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn extract_xml_text(xml: &str) -> String {
    let mut reader = Reader::from_str(xml);
    let mut out = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Text(e)) => {
                if let Ok(decoded) = e.decode() {
                    out.push_str(&decoded);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn extract_attr_value(xml_tag: &str, attr_local: &str) -> Option<String> {
    let mut reader = Reader::from_str(xml_tag);
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                return attr_val(e, attr_local.as_bytes());
            }
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
    }
}

fn local_name(raw: &[u8]) -> &[u8] {
    match raw.iter().rposition(|&b| b == b':') {
        Some(idx) => &raw[idx + 1..],
        None => raw,
    }
}

fn attr_val(e: &quick_xml::events::BytesStart<'_>, target_local: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if local_name(attr.key.as_ref()) == target_local {
            let raw = std::str::from_utf8(attr.value.as_ref()).ok()?;
            return quick_xml::escape::unescape(raw)
                .ok()
                .map(|v| v.into_owned());
        }
    }
    None
}
