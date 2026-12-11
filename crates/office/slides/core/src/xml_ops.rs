//! Pure `quick-xml` PresentationML parsers and byte-exact surgical XML rewriters.
//!
//! All functions operate strictly on UTF-8 XML strings with exact byte-span tracking so
//! untouched slides, untouched shapes, and untouched presentation metadata remain
//! byte-for-byte identical across import → edit → export.

mod slide_shapes;

use std::collections::{HashMap, HashSet};

use opc_core::RelId;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::error::SlidesError;
use crate::types::{MAX_OOXML_SLIDE_ID, MIN_OOXML_SLIDE_ID, REL_NS, REL_NS_STRICT, SlideId};

pub use slide_shapes::{
    ParagraphTemplate, ParsedShapeText, parse_slide_shapes, serialize_tx_body, splice_tx_bodies,
};

const UTF8_BOM_CHAR: char = '\u{FEFF}';
const P14_NS: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";

/// A slide reference parsed from `presentation.xml`'s `<p:sldIdLst>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresentationSlideRef {
    /// Validated unique slide identifier (normally decimal `ooxml_id`, disambiguated on duplicates).
    pub slide_id: SlideId,
    /// Numeric OOXML `p:sldId/@id` attribute value.
    pub ooxml_id: u32,
    /// Relationship identifier (`r:id`) in `presentation.xml.rels`.
    pub rel_id: RelId,
}

#[derive(Clone, Debug)]
pub(crate) struct NsScope {
    depth: usize,
    prefix: Option<String>,
    uri: String,
}

pub(crate) fn push_ns_decls(
    e: &BytesStart<'_>,
    depth: usize,
    stack: &mut Vec<NsScope>,
    part: &str,
) -> Result<(), SlidesError> {
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        let key_str =
            std::str::from_utf8(attr.key.as_ref()).map_err(|err| xml_err(part, err.to_string()))?;
        if key_str == "xmlns" {
            let uri = attr_value(&attr, part)?;
            stack.push(NsScope {
                depth,
                prefix: None,
                uri,
            });
        } else if let Some(prefix) = key_str.strip_prefix("xmlns:") {
            let uri = attr_value(&attr, part)?;
            stack.push(NsScope {
                depth,
                prefix: Some(prefix.to_owned()),
                uri,
            });
        }
    }
    Ok(())
}

pub(crate) fn pop_ns_decls(stack: &mut Vec<NsScope>, depth: usize) {
    while stack.last().is_some_and(|scope| scope.depth >= depth) {
        stack.pop();
    }
}

pub(crate) fn resolve_prefix<'a>(stack: &'a [NsScope], prefix: Option<&str>) -> Option<&'a str> {
    stack
        .iter()
        .rev()
        .find(|scope| scope.prefix.as_deref() == prefix)
        .map(|scope| scope.uri.as_str())
}

pub(crate) fn resolve_element_ns<'a>(
    e: &BytesStart<'_>,
    stack: &'a [NsScope],
    part: &str,
) -> Result<Option<&'a str>, SlidesError> {
    let qname = element_qname(e, part)?;
    let prefix = prefix_of_qname(&qname);
    Ok(resolve_prefix(stack, prefix))
}

/// Finds an active (unshadowed) namespace prefix bound to any URI in `uris`.
///
/// Returns `Some(Some("a"))` for a prefixed binding, `Some(None)` for the active default
/// namespace, or `None` if none of `uris` are currently in scope.
pub(crate) fn find_prefix_for_uris<'a>(
    stack: &'a [NsScope],
    uris: &[&str],
) -> Option<Option<&'a str>> {
    for scope in stack.iter().rev() {
        if uris.contains(&scope.uri.as_str())
            && resolve_prefix(stack, scope.prefix.as_deref()) == Some(scope.uri.as_str())
        {
            return Some(scope.prefix.as_deref());
        }
    }
    None
}

fn collect_xmlns_attrs(e: &BytesStart<'_>, part: &str) -> Result<String, SlidesError> {
    let mut out = String::new();
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        let key_str =
            std::str::from_utf8(attr.key.as_ref()).map_err(|err| xml_err(part, err.to_string()))?;
        if key_str == "xmlns" || key_str.starts_with("xmlns:") {
            let val = attr_value(&attr, part)?;
            out.push(' ');
            out.push_str(key_str);
            out.push_str("=\"");
            escape_xml_attr(&mut out, &val);
            out.push('"');
        }
    }
    Ok(out)
}

pub(crate) fn strip_bom(xml: &str) -> (usize, &str) {
    match xml.strip_prefix(UTF8_BOM_CHAR) {
        Some(rest) => (UTF8_BOM_CHAR.len_utf8(), rest),
        None => (0, xml),
    }
}

pub(crate) fn xml_err(part: &str, message: impl Into<String>) -> SlidesError {
    SlidesError::Xml {
        part: part.to_owned(),
        message: message.into(),
    }
}

pub(crate) fn decode_general_ref(e: &BytesRef<'_>) -> Result<String, String> {
    if let Ok(Some(ch)) = e.resolve_char_ref() {
        return Ok(ch.to_string());
    }
    let name = e.decode().map_err(|err| err.to_string())?;
    if let Some(resolved) = quick_xml::escape::resolve_xml_entity(name.as_ref()) {
        return Ok(resolved.to_owned());
    }
    Ok(format!("&{name};"))
}

pub(crate) fn attr_value(
    attr: &quick_xml::events::attributes::Attribute<'_>,
    part: &str,
) -> Result<String, SlidesError> {
    attr.normalized_value(XmlVersion::Implicit1_0)
        .map(std::borrow::Cow::into_owned)
        .map_err(|err| xml_err(part, err.to_string()))
}

pub(crate) fn element_qname(e: &BytesStart<'_>, part: &str) -> Result<String, SlidesError> {
    std::str::from_utf8(e.name().as_ref())
        .map(str::to_owned)
        .map_err(|err| xml_err(part, err.to_string()))
}

pub(crate) fn prefix_of_qname(qname: &str) -> Option<&str> {
    qname.split_once(':').map(|(prefix, _)| prefix)
}

pub(crate) fn qualified(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_owned()
    } else {
        format!("{prefix}:{local}")
    }
}

/// Parses the ordered slide list from a `presentation.xml` part (`<p:sldIdLst>`).
pub fn parse_presentation_slides(
    xml: &str,
    part: &str,
) -> Result<Vec<PresentationSlideRef>, SlidesError> {
    let (_, body) = strip_bom(xml);
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack: Vec<NsScope> = Vec::new();
    let mut sld_id_lst_depth: Option<usize> = None;
    let mut slides = Vec::new();
    let mut seen_ids = HashSet::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                push_ns_decls(&e, depth, &mut ns_stack, part)?;
                let local = e.local_name();
                if depth == 2 && local.as_ref() == b"sldIdLst" && sld_id_lst_depth.is_none() {
                    sld_id_lst_depth = Some(depth);
                } else if local.as_ref() == b"sldId"
                    && sld_id_lst_depth.is_some_and(|d| depth == d + 1)
                {
                    slides.push(parse_sld_id_element(&e, &ns_stack, part, &mut seen_ids)?);
                }
            }
            Ok(Event::Empty(e)) => {
                let empty_depth = depth + 1;
                push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                let local = e.local_name();
                let res =
                    if local.as_ref() == b"sldId" && sld_id_lst_depth.is_some_and(|d| depth == d) {
                        parse_sld_id_element(&e, &ns_stack, part, &mut seen_ids).map(Some)
                    } else {
                        Ok(None)
                    };
                pop_ns_decls(&mut ns_stack, empty_depth);
                if let Some(slide_ref) = res? {
                    slides.push(slide_ref);
                }
            }
            Ok(Event::End(_)) => {
                if sld_id_lst_depth == Some(depth) {
                    sld_id_lst_depth = None;
                }
                pop_ns_decls(&mut ns_stack, depth);
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| xml_err(part, "unexpected closing XML tag"))?;
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(xml_err(part, err.to_string())),
            _ => {}
        }
    }

    if depth != 0 {
        return Err(xml_err(part, "truncated XML: unclosed element before EOF"));
    }

    Ok(slides)
}

fn parse_sld_id_element(
    e: &BytesStart<'_>,
    ns_stack: &[NsScope],
    part: &str,
    seen_ids: &mut HashSet<String>,
) -> Result<PresentationSlideRef, SlidesError> {
    let mut id_attr: Option<String> = None;
    let mut rel_attr: Option<String> = None;

    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        if attr.key.local_name().as_ref() != b"id" {
            continue;
        }
        match attr.key.prefix() {
            None => {
                id_attr = Some(attr_value(&attr, part)?);
            }
            Some(prefix_bytes) => {
                let prefix = std::str::from_utf8(prefix_bytes.as_ref())
                    .map_err(|err| xml_err(part, err.to_string()))?;
                let bound_uri = resolve_prefix(ns_stack, Some(prefix));
                if matches!(bound_uri, Some(REL_NS) | Some(REL_NS_STRICT)) {
                    rel_attr = Some(attr_value(&attr, part)?);
                }
            }
        }
    }

    let id_raw = id_attr.ok_or_else(|| xml_err(part, "<sldId> missing id attribute"))?;
    let rel_raw = rel_attr.ok_or_else(|| xml_err(part, "<sldId> missing r:id attribute"))?;
    let ooxml_id = id_raw
        .parse::<u32>()
        .map_err(|_| xml_err(part, format!("invalid numeric <sldId> id `{id_raw}`")))?;
    if !(MIN_OOXML_SLIDE_ID..=MAX_OOXML_SLIDE_ID).contains(&ooxml_id) {
        return Err(xml_err(
            part,
            format!(
                "<sldId> id `{ooxml_id}` outside valid ECMA-376 range \
                 {MIN_OOXML_SLIDE_ID}..={MAX_OOXML_SLIDE_ID}"
            ),
        ));
    }

    let mut key = id_raw.clone();
    let mut suffix: u32 = 2;
    while !seen_ids.insert(key.clone()) {
        key = format!("{id_raw}~{suffix}");
        suffix += 1;
    }

    Ok(PresentationSlideRef {
        slide_id: SlideId::parse(&key)?,
        ooxml_id,
        rel_id: RelId::parse(&rel_raw)?,
    })
}

struct ParsedSectionSldIdLst {
    span: (usize, usize),
    prefix: String,
    xmlns_attrs: String,
    slide_ids: Vec<u32>,
}

struct ActiveSectionSldIdLst {
    depth: usize,
    start: usize,
    prefix: String,
    xmlns_attrs: String,
    slide_ids: Vec<u32>,
}

/// Surgically rewrites `<p:sldIdLst>` (and reconciles any `<p14:sectionLst>` inside
/// `<p:extLst>`) in `raw_xml` to match `slides`, preserving all surrounding presentation XML
/// bytes and `xmlns:*` declarations verbatim.
pub fn rewrite_presentation_slides(
    raw_xml: &str,
    slides: &[(u32, RelId)],
    part: &str,
) -> Result<String, SlidesError> {
    let (bom_len, body) = strip_bom(raw_xml);
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack: Vec<NsScope> = Vec::new();
    let mut p_prefix: String = "p".to_owned();
    let mut r_prefix: String = "r".to_owned();
    let mut sld_list_xmlns: String = String::new();
    let mut root_open_end: Option<usize> = None;
    let mut master_list_depth: Option<usize> = None;
    let mut master_list_end: Option<usize> = None;
    let mut sld_list_depth: Option<usize> = None;
    let mut sld_list_start: Option<usize> = None;
    let mut sld_list_span: Option<(usize, usize)> = None;

    let mut section_lst_depth: Option<usize> = None;
    let mut section_depth: Option<usize> = None;
    let mut active_sec_list: Option<ActiveSectionSldIdLst> = None;
    let mut sections: Vec<ParsedSectionSldIdLst> = Vec::new();

    loop {
        let ev_start = bom_len + reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                depth += 1;
                push_ns_decls(&e, depth, &mut ns_stack, part)?;
                let local = e.local_name();

                if depth == 1 {
                    let qname = element_qname(&e, part)?;
                    p_prefix = prefix_of_qname(&qname).unwrap_or("").to_owned();
                    if let Some(Some(pref)) =
                        find_prefix_for_uris(&ns_stack, &[REL_NS, REL_NS_STRICT])
                    {
                        r_prefix = pref.to_owned();
                    }
                    root_open_end = Some(ev_end);
                } else if depth == 2 {
                    match local.as_ref() {
                        b"sldIdLst" if sld_list_span.is_none() => {
                            let qname = element_qname(&e, part)?;
                            p_prefix = prefix_of_qname(&qname).unwrap_or("").to_owned();
                            if let Some(Some(pref)) =
                                find_prefix_for_uris(&ns_stack, &[REL_NS, REL_NS_STRICT])
                            {
                                r_prefix = pref.to_owned();
                            }
                            sld_list_xmlns = collect_xmlns_attrs(&e, part)?;
                            sld_list_depth = Some(depth);
                            sld_list_start = Some(ev_start);
                        }
                        b"sldMasterIdLst" => {
                            master_list_depth = Some(depth);
                        }
                        _ => {}
                    }
                } else if resolve_element_ns(&e, &ns_stack, part)? == Some(P14_NS) {
                    match local.as_ref() {
                        b"sectionLst" if section_lst_depth.is_none() => {
                            section_lst_depth = Some(depth);
                        }
                        b"section"
                            if section_lst_depth.is_some_and(|d| depth == d + 1)
                                && section_depth.is_none() =>
                        {
                            section_depth = Some(depth);
                        }
                        b"sldIdLst"
                            if section_depth.is_some_and(|d| depth == d + 1)
                                && active_sec_list.is_none() =>
                        {
                            let qname = element_qname(&e, part)?;
                            active_sec_list = Some(ActiveSectionSldIdLst {
                                depth,
                                start: ev_start,
                                prefix: prefix_of_qname(&qname).unwrap_or("").to_owned(),
                                xmlns_attrs: collect_xmlns_attrs(&e, part)?,
                                slide_ids: Vec::new(),
                            });
                        }
                        b"sldId"
                            if active_sec_list
                                .as_ref()
                                .is_some_and(|s| depth == s.depth + 1) =>
                        {
                            if let Some(id) = parse_section_sld_id(&e, part)?
                                && let Some(sec) = active_sec_list.as_mut()
                            {
                                sec.slide_ids.push(id);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                let empty_depth = depth + 1;
                push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                let local = e.local_name();

                if depth == 1 {
                    match local.as_ref() {
                        b"sldIdLst" if sld_list_span.is_none() => {
                            let qname = element_qname(&e, part)?;
                            p_prefix = prefix_of_qname(&qname).unwrap_or("").to_owned();
                            if let Some(Some(pref)) =
                                find_prefix_for_uris(&ns_stack, &[REL_NS, REL_NS_STRICT])
                            {
                                r_prefix = pref.to_owned();
                            }
                            sld_list_xmlns = collect_xmlns_attrs(&e, part)?;
                            sld_list_span = Some((ev_start, ev_end));
                        }
                        b"sldMasterIdLst" => {
                            master_list_end = Some(ev_end);
                        }
                        _ => {}
                    }
                } else if resolve_element_ns(&e, &ns_stack, part)? == Some(P14_NS) {
                    match local.as_ref() {
                        b"sldIdLst"
                            if section_depth == Some(depth) && active_sec_list.is_none() =>
                        {
                            let qname = element_qname(&e, part)?;
                            sections.push(ParsedSectionSldIdLst {
                                span: (ev_start, ev_end),
                                prefix: prefix_of_qname(&qname).unwrap_or("").to_owned(),
                                xmlns_attrs: collect_xmlns_attrs(&e, part)?,
                                slide_ids: Vec::new(),
                            });
                        }
                        b"sldId" if active_sec_list.as_ref().is_some_and(|s| depth == s.depth) => {
                            if let Some(id) = parse_section_sld_id(&e, part)?
                                && let Some(sec) = active_sec_list.as_mut()
                            {
                                sec.slide_ids.push(id);
                            }
                        }
                        _ => {}
                    }
                }

                pop_ns_decls(&mut ns_stack, empty_depth);
            }
            Ok(Event::End(_)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                if sld_list_depth == Some(depth) {
                    if let Some(start) = sld_list_start.take() {
                        sld_list_span = Some((start, ev_end));
                    }
                    sld_list_depth = None;
                }
                if master_list_depth == Some(depth) {
                    master_list_end = Some(ev_end);
                    master_list_depth = None;
                }
                if active_sec_list.as_ref().is_some_and(|s| s.depth == depth) {
                    let sec = active_sec_list.take().expect("active_sec_list set");
                    sections.push(ParsedSectionSldIdLst {
                        span: (sec.start, ev_end),
                        prefix: sec.prefix,
                        xmlns_attrs: sec.xmlns_attrs,
                        slide_ids: sec.slide_ids,
                    });
                }
                if section_depth == Some(depth) {
                    section_depth = None;
                }
                if section_lst_depth == Some(depth) {
                    section_lst_depth = None;
                }
                pop_ns_decls(&mut ns_stack, depth);
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| xml_err(part, "unexpected closing XML tag"))?;
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(xml_err(part, err.to_string())),
            _ => {}
        }
    }

    if depth != 0 {
        return Err(xml_err(part, "truncated XML: unclosed element before EOF"));
    }

    let (start, end) = if let Some(span) = sld_list_span {
        span
    } else if let Some(pos) = master_list_end.or(root_open_end) {
        (pos, pos)
    } else {
        return Err(xml_err(part, "missing <presentation> root element"));
    };

    let mut replacements = vec![(
        start,
        end,
        render_sld_id_lst(&p_prefix, &r_prefix, &sld_list_xmlns, slides),
    )];

    if !sections.is_empty() {
        let live_ids: Vec<u32> = slides.iter().map(|(id, _)| *id).collect();
        let reconciled = reconcile_section_assignments(&sections, &live_ids);
        for (sec, ids) in sections.iter().zip(reconciled) {
            replacements.push((
                sec.span.0,
                sec.span.1,
                render_section_sld_id_lst(&sec.prefix, &sec.xmlns_attrs, &ids),
            ));
        }
    }

    Ok(splice_tx_bodies(raw_xml, &replacements))
}

fn parse_section_sld_id(e: &BytesStart<'_>, part: &str) -> Result<Option<u32>, SlidesError> {
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        if attr.key.prefix().is_none() && attr.key.local_name().as_ref() == b"id" {
            let val = attr_value(&attr, part)?;
            return Ok(val.parse::<u32>().ok());
        }
    }
    Ok(None)
}

/// Partitions `live_ids` across `sections` so that:
/// 1. Every live slide id appears in exactly one section, and
/// 2. Concatenating all sections' slide ids equals `live_ids` in exact display order,
///    preserving as many original section memberships as possible (LNDS).
fn reconcile_section_assignments(
    sections: &[ParsedSectionSldIdLst],
    live_ids: &[u32],
) -> Vec<Vec<u32>> {
    let mut out = vec![Vec::new(); sections.len()];
    if sections.is_empty() || live_ids.is_empty() {
        return out;
    }

    let mut orig_section: HashMap<u32, usize> = HashMap::new();
    for (sec_idx, sec) in sections.iter().enumerate() {
        for &id in &sec.slide_ids {
            orig_section.entry(id).or_insert(sec_idx);
        }
    }

    let orig: Vec<Option<usize>> = live_ids
        .iter()
        .map(|id| orig_section.get(id).copied())
        .collect();

    // Longest non-decreasing subsequence of known original section indices.
    let n = orig.len();
    let mut dp_len = vec![0usize; n];
    let mut dp_prev = vec![usize::MAX; n];
    let mut best_end: Option<usize> = None;

    for i in 0..n {
        let Some(sec_i) = orig[i] else {
            continue;
        };
        dp_len[i] = 1;
        for j in 0..i {
            if let Some(sec_j) = orig[j]
                && sec_j <= sec_i
                && dp_len[j] + 1 > dp_len[i]
            {
                dp_len[i] = dp_len[j] + 1;
                dp_prev[i] = j;
            }
        }
        if best_end.is_none_or(|b| dp_len[i] > dp_len[b]) {
            best_end = Some(i);
        }
    }

    let mut kept = vec![false; n];
    let mut cursor = best_end;
    while let Some(idx) = cursor {
        kept[idx] = true;
        let prev = dp_prev[idx];
        cursor = (prev != usize::MAX).then_some(prev);
    }

    // Assign kept slides to their original sections; moved/duplicated slides inherit
    // their nearest kept neighbor's section (preferring left neighbor, then right, else 0).
    let mut assigned = vec![0usize; n];
    for i in 0..n {
        if kept[i] {
            assigned[i] = orig[i].unwrap_or(0);
        }
    }
    for i in 0..n {
        if kept[i] {
            continue;
        }
        let left = (0..i).rev().find(|&j| kept[j]).map(|j| assigned[j]);
        let right = (i + 1..n).find(|&j| kept[j]).map(|j| assigned[j]);
        assigned[i] = left.or(right).unwrap_or(0);
    }

    for (id, sec_idx) in live_ids.iter().zip(assigned) {
        out[sec_idx].push(*id);
    }
    out
}

fn render_sld_id_lst(
    p_prefix: &str,
    r_prefix: &str,
    xmlns_attrs: &str,
    slides: &[(u32, RelId)],
) -> String {
    if slides.is_empty() {
        return String::new();
    }
    let list_tag = qualified(p_prefix, "sldIdLst");
    let item_tag = qualified(p_prefix, "sldId");
    let rel_attr = qualified(r_prefix, "id");

    let mut out = String::with_capacity(slides.len() * 48 + xmlns_attrs.len() + 32);
    out.push('<');
    out.push_str(&list_tag);
    out.push_str(xmlns_attrs);
    out.push('>');
    for (ooxml_id, rel_id) in slides {
        out.push('<');
        out.push_str(&item_tag);
        out.push_str(" id=\"");
        out.push_str(&ooxml_id.to_string());
        out.push_str("\" ");
        out.push_str(&rel_attr);
        out.push_str("=\"");
        escape_xml_attr(&mut out, rel_id.as_str());
        out.push_str("\"/>");
    }
    out.push_str("</");
    out.push_str(&list_tag);
    out.push('>');
    out
}

fn render_section_sld_id_lst(prefix: &str, xmlns_attrs: &str, slide_ids: &[u32]) -> String {
    let list_tag = qualified(prefix, "sldIdLst");
    if slide_ids.is_empty() {
        return format!("<{list_tag}{xmlns_attrs}/>");
    }
    let item_tag = qualified(prefix, "sldId");
    let mut out = String::with_capacity(slide_ids.len() * 28 + xmlns_attrs.len() + 32);
    out.push('<');
    out.push_str(&list_tag);
    out.push_str(xmlns_attrs);
    out.push('>');
    for id in slide_ids {
        out.push('<');
        out.push_str(&item_tag);
        out.push_str(" id=\"");
        out.push_str(&id.to_string());
        out.push_str("\"/>");
    }
    out.push_str("</");
    out.push_str(&list_tag);
    out.push('>');
    out
}

fn escape_xml_attr(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            _ => out.push(ch),
        }
    }
}

#[cfg(test)]
mod test;
