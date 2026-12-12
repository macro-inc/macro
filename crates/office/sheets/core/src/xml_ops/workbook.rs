//! SpreadsheetML `workbook.xml` parser and surgical `<sheets>` rewriter.

use std::collections::HashSet;

use opc_core::RelId;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::error::SheetsError;
use crate::schema::WorkbookSheetEntry;
use crate::types::{
    MAX_OOXML_SHEET_ID, MIN_OOXML_SHEET_ID, REL_NS, REL_NS_STRICT, SML_NS_STRICT, SheetId,
    SheetName,
};
use crate::xml_ops::{
    AltContentFrame, NsScope, attr_value, collect_xmlns_attrs, element_qname, escape_xml_attr,
    find_prefix_for_uris, handle_alt_content_empty, handle_alt_content_end,
    handle_alt_content_start, is_alt_skipping, is_sml_ns, pop_ns_decls, prefix_of_qname,
    push_ns_decls, qualified, resolve_element_ns, resolve_prefix, splice_spans, strip_bom, xml_err,
};

/// A sheet reference parsed from `workbook.xml`'s `<sheets>` list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkbookSheetRef {
    /// Validated unique sheet identifier (decimal `ooxml_id`, disambiguated on duplicates).
    pub sheet_id: SheetId,
    /// Numeric OOXML `<sheet sheetId="..."/>` attribute value.
    pub ooxml_id: u32,
    /// Validated Excel sheet tab name (`<sheet name="..."/>`).
    pub name: SheetName,
    /// Optional OOXML visibility state (`"visible"`, `"hidden"`, `"veryHidden"`).
    pub state: Option<String>,
    /// Relationship identifier (`r:id`) in `workbook.xml.rels`.
    pub rel_id: RelId,
}

/// Parsed workbook sheet list and OOXML namespace dialect from `workbook.xml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedWorkbook {
    /// `true` when `workbook.xml` uses ISO/IEC 29500 Strict OOXML namespaces.
    pub strict_ooxml: bool,
    /// Ordered sheet references from `<sheets>`.
    pub sheets: Vec<WorkbookSheetRef>,
}

/// Parses the ordered `<sheets>` list from `workbook.xml`.
pub fn parse_workbook_sheets(xml: &str, part: &str) -> Result<ParsedWorkbook, SheetsError> {
    let (_, body) = strip_bom(xml);
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack: Vec<NsScope> = Vec::new();
    let mut alt_stack: Vec<AltContentFrame> = Vec::new();
    let mut sheets_depth: Option<usize> = None;
    let mut strict_ooxml = false;
    let mut sheets = Vec::new();
    let mut seen_ids = HashSet::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                push_ns_decls(&e, depth, &mut ns_stack, part)?;
                if is_alt_skipping(&alt_stack) {
                    continue;
                }
                if handle_alt_content_start(&e, depth, &ns_stack, &mut alt_stack, part)? {
                    continue;
                }

                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                if depth == 1 && elem_ns == Some(SML_NS_STRICT) {
                    strict_ooxml = true;
                }

                if is_sml_ns(elem_ns) {
                    if depth == 2 && local.as_ref() == b"sheets" && sheets_depth.is_none() {
                        sheets_depth = Some(depth);
                    } else if local.as_ref() == b"sheet" && sheets_depth.is_some() {
                        sheets.push(parse_sheet_element(&e, &ns_stack, part, &mut seen_ids)?);
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if is_alt_skipping(&alt_stack) {
                    continue;
                }
                let empty_depth = depth + 1;
                push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                let handled_alt =
                    handle_alt_content_empty(&e, depth, &ns_stack, &mut alt_stack, part)?;
                let res = if !handled_alt {
                    let local = e.local_name();
                    let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;
                    if is_sml_ns(elem_ns) && local.as_ref() == b"sheet" && sheets_depth.is_some() {
                        parse_sheet_element(&e, &ns_stack, part, &mut seen_ids).map(Some)
                    } else {
                        Ok(None)
                    }
                } else {
                    Ok(None)
                };
                pop_ns_decls(&mut ns_stack, empty_depth);
                if let Some(sheet_ref) = res? {
                    sheets.push(sheet_ref);
                }
            }
            Ok(Event::End(_)) => {
                let was_alt_skipping = handle_alt_content_end(depth, &mut alt_stack);
                if !was_alt_skipping && !is_alt_skipping(&alt_stack) && sheets_depth == Some(depth)
                {
                    sheets_depth = None;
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

    Ok(ParsedWorkbook {
        strict_ooxml,
        sheets,
    })
}

fn parse_sheet_element(
    e: &BytesStart<'_>,
    ns_stack: &[NsScope],
    part: &str,
    seen_ids: &mut HashSet<String>,
) -> Result<WorkbookSheetRef, SheetsError> {
    let mut name_attr: Option<String> = None;
    let mut sheet_id_attr: Option<String> = None;
    let mut state_attr: Option<String> = None;
    let mut rel_attr: Option<String> = None;

    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        match attr.key.prefix() {
            None => match attr.key.local_name().as_ref() {
                b"name" => name_attr = Some(attr_value(&attr, part)?),
                b"sheetId" => sheet_id_attr = Some(attr_value(&attr, part)?),
                b"state" => state_attr = Some(attr_value(&attr, part)?),
                _ => {}
            },
            Some(prefix_bytes) if attr.key.local_name().as_ref() == b"id" => {
                let prefix = std::str::from_utf8(prefix_bytes.as_ref())
                    .map_err(|err| xml_err(part, err.to_string()))?;
                let bound_uri = resolve_prefix(ns_stack, Some(prefix));
                if matches!(bound_uri, Some(REL_NS) | Some(REL_NS_STRICT)) {
                    rel_attr = Some(attr_value(&attr, part)?);
                }
            }
            Some(_) => {}
        }
    }

    let name_raw = name_attr.ok_or_else(|| xml_err(part, "<sheet> missing name attribute"))?;
    let id_raw = sheet_id_attr.ok_or_else(|| xml_err(part, "<sheet> missing sheetId attribute"))?;
    let rel_raw = rel_attr.ok_or_else(|| xml_err(part, "<sheet> missing r:id attribute"))?;

    let ooxml_id = id_raw
        .parse::<u32>()
        .map_err(|_| xml_err(part, format!("invalid numeric <sheet> sheetId `{id_raw}`")))?;
    if !(MIN_OOXML_SHEET_ID..=MAX_OOXML_SHEET_ID).contains(&ooxml_id) {
        return Err(xml_err(
            part,
            format!(
                "<sheet> sheetId `{ooxml_id}` outside valid range \
                 {MIN_OOXML_SHEET_ID}..={MAX_OOXML_SHEET_ID}"
            ),
        ));
    }

    let mut key = id_raw.clone();
    let mut suffix: u32 = 2;
    while !seen_ids.insert(key.clone()) {
        key = format!("{id_raw}~{suffix}");
        suffix += 1;
    }

    let state = state_attr.filter(|s| !s.is_empty());

    Ok(WorkbookSheetRef {
        sheet_id: SheetId::parse(&key)?,
        ooxml_id,
        name: SheetName::parse(&name_raw)?,
        state,
        rel_id: RelId::parse(&rel_raw)?,
    })
}

/// Surgically rewrites `<sheets>...</sheets>` in `raw_xml` to match `sheets`, preserving
/// every surrounding byte, namespace declaration, `<bookViews>`, `<definedNames>`, and `<calcPr>`.
pub(crate) fn rewrite_workbook_sheets(
    raw_xml: &str,
    sheets: &[WorkbookSheetEntry],
    part: &str,
) -> Result<String, SheetsError> {
    let (bom_len, body) = strip_bom(raw_xml);
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack: Vec<NsScope> = Vec::new();
    let mut sml_prefix = String::new();
    let mut r_prefix: Option<String> = None;
    let mut strict_ooxml = false;
    let mut sheets_xmlns = String::new();
    let mut sheets_bound_prefixes: HashSet<String> = HashSet::new();
    let mut root_open_end: Option<usize> = None;
    let mut sheets_depth: Option<usize> = None;
    let mut sheets_start: Option<usize> = None;
    let mut sheets_span: Option<(usize, usize)> = None;

    loop {
        let ev_start = bom_len + reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                depth += 1;
                push_ns_decls(&e, depth, &mut ns_stack, part)?;
                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;

                if depth == 1 {
                    let qname = element_qname(&e, part)?;
                    sml_prefix = prefix_of_qname(&qname).unwrap_or("").to_owned();
                    strict_ooxml = elem_ns == Some(SML_NS_STRICT);
                    if let Some(Some(pref)) =
                        find_prefix_for_uris(&ns_stack, &[REL_NS, REL_NS_STRICT])
                    {
                        r_prefix = Some(pref.to_owned());
                    }
                    root_open_end = Some(ev_end);
                } else if depth == 2
                    && local.as_ref() == b"sheets"
                    && is_sml_ns(elem_ns)
                    && sheets_span.is_none()
                {
                    let qname = element_qname(&e, part)?;
                    sml_prefix = prefix_of_qname(&qname).unwrap_or("").to_owned();
                    if let Some(Some(pref)) =
                        find_prefix_for_uris(&ns_stack, &[REL_NS, REL_NS_STRICT])
                    {
                        r_prefix = Some(pref.to_owned());
                    }
                    sheets_xmlns = collect_xmlns_attrs(&e, part)?;
                    sheets_bound_prefixes = collect_bound_prefixes(&e, part)?;
                    sheets_depth = Some(depth);
                    sheets_start = Some(ev_start);
                }
            }
            Ok(Event::Empty(e)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                let empty_depth = depth + 1;
                push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                let local = e.local_name();
                let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;

                if depth == 1
                    && local.as_ref() == b"sheets"
                    && is_sml_ns(elem_ns)
                    && sheets_span.is_none()
                {
                    let qname = element_qname(&e, part)?;
                    sml_prefix = prefix_of_qname(&qname).unwrap_or("").to_owned();
                    if let Some(Some(pref)) =
                        find_prefix_for_uris(&ns_stack, &[REL_NS, REL_NS_STRICT])
                    {
                        r_prefix = Some(pref.to_owned());
                    }
                    sheets_xmlns = collect_xmlns_attrs(&e, part)?;
                    sheets_bound_prefixes = collect_bound_prefixes(&e, part)?;
                    sheets_span = Some((ev_start, ev_end));
                }

                pop_ns_decls(&mut ns_stack, empty_depth);
            }
            Ok(Event::End(_)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                if sheets_depth == Some(depth) {
                    if let Some(start) = sheets_start.take() {
                        sheets_span = Some((start, ev_end));
                    }
                    sheets_depth = None;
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

    let (start, end) = if let Some(span) = sheets_span {
        span
    } else if let Some(pos) = root_open_end {
        (pos, pos)
    } else {
        return Err(xml_err(part, "missing <workbook> root element"));
    };

    let (actual_r_prefix, extra_rel_xmlns) = match r_prefix {
        Some(pref) => (pref, String::new()),
        None => {
            let ns = if strict_ooxml { REL_NS_STRICT } else { REL_NS };
            let chosen = choose_unbound_rel_prefix(&sheets_bound_prefixes);
            let decl = format!(r#" xmlns:{chosen}="{ns}""#);
            (chosen, decl)
        }
    };

    let rendered = render_sheets_element(
        &sml_prefix,
        &actual_r_prefix,
        &format!("{sheets_xmlns}{extra_rel_xmlns}"),
        sheets,
    );

    Ok(splice_spans(raw_xml, &[(start, end, rendered)]))
}

fn collect_bound_prefixes(e: &BytesStart<'_>, part: &str) -> Result<HashSet<String>, SheetsError> {
    let mut prefixes = HashSet::new();
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        let key_str =
            std::str::from_utf8(attr.key.as_ref()).map_err(|err| xml_err(part, err.to_string()))?;
        if let Some(prefix) = key_str.strip_prefix("xmlns:") {
            prefixes.insert(prefix.to_owned());
        }
    }
    Ok(prefixes)
}

fn choose_unbound_rel_prefix(bound: &HashSet<String>) -> String {
    if !bound.contains("r") {
        return "r".to_owned();
    }
    let mut idx: u32 = 1;
    loop {
        let candidate = format!("r_rel{idx}");
        if !bound.contains(&candidate) {
            return candidate;
        }
        idx += 1;
    }
}

fn render_sheets_element(
    sml_prefix: &str,
    r_prefix: &str,
    xmlns_attrs: &str,
    sheets: &[WorkbookSheetEntry],
) -> String {
    let list_tag = qualified(sml_prefix, "sheets");
    let item_tag = qualified(sml_prefix, "sheet");
    let rel_attr = qualified(r_prefix, "id");

    let mut out = String::with_capacity(sheets.len() * 64 + xmlns_attrs.len() + 32);
    out.push('<');
    out.push_str(&list_tag);
    out.push_str(xmlns_attrs);
    out.push('>');

    for sheet in sheets {
        out.push('<');
        out.push_str(&item_tag);
        out.push_str(" name=\"");
        escape_xml_attr(&mut out, sheet.name.as_str());
        out.push_str("\" sheetId=\"");
        out.push_str(&sheet.ooxml_id.to_string());
        out.push('"');
        if let Some(state) = sheet.state.as_deref()
            && !state.is_empty()
        {
            out.push_str(" state=\"");
            escape_xml_attr(&mut out, state);
            out.push('"');
        }
        out.push(' ');
        out.push_str(&rel_attr);
        out.push_str("=\"");
        escape_xml_attr(&mut out, sheet.rel_id.as_str());
        out.push_str("\"/>");
    }

    out.push_str("</");
    out.push_str(&list_tag);
    out.push('>');
    out
}
