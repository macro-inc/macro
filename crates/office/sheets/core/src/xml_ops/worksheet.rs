//! SpreadsheetML worksheet `<sheetData>` parser and byte-span scanner.

use std::collections::BTreeMap;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::error::SheetsError;
use crate::types::{CachedValue, CellRef, CellValue, normalize_finite};
use crate::xml_ops::{
    AltContentFrame, NsScope, attr_value, collect_xmlns_attrs, decode_general_ref, element_qname,
    escape_xml_attr, handle_alt_content_empty, handle_alt_content_end, handle_alt_content_start,
    is_alt_skipping, is_sml_ns, pop_ns_decls, prefix_of_qname, push_ns_decls, resolve_element_ns,
    strip_bom, xml_err,
};

/// A single parsed cell from `<sheetData>`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedCell {
    /// Canonical cell reference (`A1`..=`XFD1048576`).
    pub cell_ref: CellRef,
    /// Parsed typed cell value or formula.
    pub value: CellValue,
    /// Preserved OOXML `s="..."` style index attribute, if present.
    pub style_idx: Option<u32>,
}

/// Parsed worksheet summary extracted from a `/xl/worksheets/sheetN.xml` part.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedWorksheet {
    /// Non-empty cells in ascending `(row, col)` order.
    pub cells: BTreeMap<CellRef, ParsedCell>,
    /// `true` when the root element is `<worksheet>` (vs chartsheet / macrosheet / dialogsheet).
    pub is_worksheet: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct OriginalCell {
    pub raw_xml: String,
    pub has_explicit_r: bool,
    pub value: CellValue,
    pub style_idx: Option<u32>,
    pub shared_master_si: Option<u32>,
    pub shared_slave_si: Option<u32>,
}

pub(crate) struct WorksheetLayout {
    pub is_worksheet: bool,
    pub sml_prefix: String,
    pub sheet_data_xmlns: String,
    pub sheet_data_span: Option<(usize, usize)>,
    pub dimension_span: Option<(usize, usize, String, String)>,
    pub row_attrs: BTreeMap<u32, String>,
    pub orig_cells: BTreeMap<CellRef, OriginalCell>,
}

struct ActiveCell {
    depth: usize,
    start: usize,
    cell_ref: CellRef,
    has_explicit_r: bool,
    cell_type: Option<String>,
    style_idx: Option<u32>,
    has_formula: bool,
    formula_text: String,
    shared_master_si: Option<u32>,
    shared_slave_si: Option<u32>,
    has_value: bool,
    value_text: String,
    inline_text: String,
    in_f_depth: Option<usize>,
    in_v_depth: Option<usize>,
    in_is_depth: Option<usize>,
    in_is_r_depth: Option<usize>,
    in_is_t_depth: Option<usize>,
    skip_rph_depth: Option<usize>,
}

/// Parses all cells inside `<sheetData>` of a worksheet XML part.
pub fn parse_worksheet_cells(
    xml: &str,
    shared_strings: &[String],
    part: &str,
) -> Result<ParsedWorksheet, SheetsError> {
    let layout = scan_worksheet(xml, shared_strings, part)?;
    let mut cells = BTreeMap::new();
    for (cell_ref, orig) in layout.orig_cells {
        if !orig.value.is_empty() {
            cells.insert(
                cell_ref,
                ParsedCell {
                    cell_ref,
                    value: orig.value,
                    style_idx: orig.style_idx,
                },
            );
        }
    }
    Ok(ParsedWorksheet {
        cells,
        is_worksheet: layout.is_worksheet,
    })
}

pub(crate) fn scan_worksheet(
    xml: &str,
    shared_strings: &[String],
    part: &str,
) -> Result<WorksheetLayout, SheetsError> {
    let (bom_len, body) = strip_bom(xml);
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut ns_stack: Vec<NsScope> = Vec::new();
    let mut alt_stack: Vec<AltContentFrame> = Vec::new();

    let mut is_worksheet = false;
    let mut sml_prefix = String::new();
    let mut sheet_data_xmlns = String::new();
    let mut sheet_data_depth: Option<usize> = None;
    let mut sheet_data_start: Option<usize> = None;
    let mut sheet_data_span: Option<(usize, usize)> = None;
    let mut dimension_span: Option<(usize, usize, String, String)> = None;
    let mut dimension_active: Option<(usize, usize, String, String)> = None;

    let mut row_attrs: BTreeMap<u32, String> = BTreeMap::new();
    let mut orig_cells: BTreeMap<CellRef, OriginalCell> = BTreeMap::new();

    let mut active_row_depth: Option<usize> = None;
    let mut current_row_num: u32 = 0;
    let mut current_col_num: u32 = 0;
    let mut active_cell: Option<ActiveCell> = None;

    loop {
        let ev_start = bom_len + reader.buffer_position() as usize;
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

                if depth == 1 {
                    if is_sml_ns(elem_ns) && local.as_ref() == b"worksheet" {
                        is_worksheet = true;
                        let qname = element_qname(&e, part)?;
                        sml_prefix = prefix_of_qname(&qname).unwrap_or("").to_owned();
                    }
                    continue;
                }

                if !is_worksheet || !is_sml_ns(elem_ns) {
                    continue;
                }

                if depth == 2 {
                    match local.as_ref() {
                        b"dimension" if dimension_span.is_none() => {
                            let qname = element_qname(&e, part)?;
                            let pref = prefix_of_qname(&qname).unwrap_or("").to_owned();
                            let dim_xmlns = collect_xmlns_attrs(&e, part)?;
                            dimension_active = Some((depth, ev_start, pref, dim_xmlns));
                        }
                        b"sheetData" if sheet_data_span.is_none() => {
                            let qname = element_qname(&e, part)?;
                            sml_prefix = prefix_of_qname(&qname).unwrap_or("").to_owned();
                            sheet_data_xmlns = collect_xmlns_attrs(&e, part)?;
                            sheet_data_depth = Some(depth);
                            sheet_data_start = Some(ev_start);
                        }
                        _ => {}
                    }
                    continue;
                }

                if sheet_data_depth.is_some()
                    && local.as_ref() == b"row"
                    && active_row_depth.is_none()
                {
                    let (row_num, preserved_attrs) = parse_row_start(&e, current_row_num, part)?;
                    current_row_num = row_num;
                    current_col_num = 0;
                    active_row_depth = Some(depth);
                    if !preserved_attrs.is_empty() {
                        row_attrs.insert(row_num, preserved_attrs);
                    }
                    continue;
                }

                if active_row_depth.is_some() && local.as_ref() == b"c" && active_cell.is_none() {
                    let (cell_ref, has_explicit_r, cell_type, style_idx) =
                        parse_cell_start(&e, current_row_num, current_col_num, part)?;
                    current_col_num = cell_ref.col();
                    active_cell = Some(ActiveCell {
                        depth,
                        start: ev_start,
                        cell_ref,
                        has_explicit_r,
                        cell_type,
                        style_idx,
                        has_formula: false,
                        formula_text: String::new(),
                        shared_master_si: None,
                        shared_slave_si: None,
                        has_value: false,
                        value_text: String::new(),
                        inline_text: String::new(),
                        in_f_depth: None,
                        in_v_depth: None,
                        in_is_depth: None,
                        in_is_r_depth: None,
                        in_is_t_depth: None,
                        skip_rph_depth: None,
                    });
                    continue;
                }

                if let Some(cell) = active_cell.as_mut() {
                    handle_cell_child_start(cell, &e, depth, part)?;
                }
            }
            Ok(Event::Empty(e)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                if is_alt_skipping(&alt_stack) {
                    continue;
                }
                let empty_depth = depth + 1;
                push_ns_decls(&e, empty_depth, &mut ns_stack, part)?;
                let handled_alt =
                    handle_alt_content_empty(&e, depth, &ns_stack, &mut alt_stack, part)?;
                let res = (|| -> Result<(), SheetsError> {
                    if handled_alt {
                        return Ok(());
                    }
                    let local = e.local_name();
                    let elem_ns = resolve_element_ns(&e, &ns_stack, part)?;

                    if depth == 0 && is_sml_ns(elem_ns) && local.as_ref() == b"worksheet" {
                        is_worksheet = true;
                        let qname = element_qname(&e, part)?;
                        sml_prefix = prefix_of_qname(&qname).unwrap_or("").to_owned();
                        return Ok(());
                    }
                    if !is_worksheet || !is_sml_ns(elem_ns) {
                        return Ok(());
                    }

                    if depth == 1 {
                        match local.as_ref() {
                            b"dimension" if dimension_span.is_none() => {
                                let qname = element_qname(&e, part)?;
                                let pref = prefix_of_qname(&qname).unwrap_or("").to_owned();
                                let dim_xmlns = collect_xmlns_attrs(&e, part)?;
                                dimension_span = Some((ev_start, ev_end, pref, dim_xmlns));
                            }
                            b"sheetData" if sheet_data_span.is_none() => {
                                let qname = element_qname(&e, part)?;
                                sml_prefix = prefix_of_qname(&qname).unwrap_or("").to_owned();
                                sheet_data_xmlns = collect_xmlns_attrs(&e, part)?;
                                sheet_data_span = Some((ev_start, ev_end));
                            }
                            _ => {}
                        }
                    } else if sheet_data_depth.is_some()
                        && active_row_depth.is_none()
                        && local.as_ref() == b"row"
                    {
                        let (row_num, preserved_attrs) =
                            parse_row_start(&e, current_row_num, part)?;
                        current_row_num = row_num;
                        current_col_num = 0;
                        if !preserved_attrs.is_empty() {
                            row_attrs.insert(row_num, preserved_attrs);
                        }
                    } else if active_row_depth.is_some()
                        && active_cell.is_none()
                        && local.as_ref() == b"c"
                    {
                        let (cell_ref, has_explicit_r, _cell_type, style_idx) =
                            parse_cell_start(&e, current_row_num, current_col_num, part)?;
                        current_col_num = cell_ref.col();
                        orig_cells.insert(
                            cell_ref,
                            OriginalCell {
                                raw_xml: xml[ev_start..ev_end].to_owned(),
                                has_explicit_r,
                                value: CellValue::Empty,
                                style_idx,
                                shared_master_si: None,
                                shared_slave_si: None,
                            },
                        );
                    } else if let Some(cell) = active_cell.as_mut()
                        && depth == cell.depth
                    {
                        match local.as_ref() {
                            b"f" => {
                                cell.has_formula = true;
                                inspect_formula_attrs(&e, cell, part)?;
                            }
                            b"v" => {
                                cell.has_value = true;
                            }
                            _ => {}
                        }
                    }
                    Ok(())
                })();
                pop_ns_decls(&mut ns_stack, empty_depth);
                res?;
            }
            Ok(Event::Text(e)) => {
                if !is_alt_skipping(&alt_stack)
                    && let Some(cell) = active_cell.as_mut()
                    && cell.skip_rph_depth.is_none()
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    push_cell_text(cell, &decoded);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if !is_alt_skipping(&alt_stack)
                    && let Some(cell) = active_cell.as_mut()
                    && cell.skip_rph_depth.is_none()
                {
                    let decoded = decode_general_ref(&e).map_err(|msg| xml_err(part, msg))?;
                    push_cell_text(cell, &decoded);
                }
            }
            Ok(Event::CData(e)) => {
                if !is_alt_skipping(&alt_stack)
                    && let Some(cell) = active_cell.as_mut()
                    && cell.skip_rph_depth.is_none()
                {
                    let decoded = e.decode().map_err(|err| xml_err(part, err.to_string()))?;
                    push_cell_text(cell, &decoded);
                }
            }
            Ok(Event::End(_)) => {
                let ev_end = bom_len + reader.buffer_position() as usize;
                let was_alt_skipping = handle_alt_content_end(depth, &mut alt_stack);

                if !was_alt_skipping && !is_alt_skipping(&alt_stack) {
                    if let Some(cell) = active_cell.as_mut() {
                        if cell.skip_rph_depth == Some(depth) {
                            cell.skip_rph_depth = None;
                        }
                        if cell.in_f_depth == Some(depth) {
                            cell.in_f_depth = None;
                        }
                        if cell.in_v_depth == Some(depth) {
                            cell.in_v_depth = None;
                        }
                        if cell.in_is_t_depth == Some(depth) {
                            cell.in_is_t_depth = None;
                        }
                        if cell.in_is_r_depth == Some(depth) {
                            cell.in_is_r_depth = None;
                        }
                        if cell.in_is_depth == Some(depth) {
                            cell.in_is_depth = None;
                        }
                        if depth == cell.depth {
                            let finished = active_cell.take().expect("active_cell set");
                            let value = finalize_cell_value(&finished, shared_strings);
                            orig_cells.insert(
                                finished.cell_ref,
                                OriginalCell {
                                    raw_xml: xml[finished.start..ev_end].to_owned(),
                                    has_explicit_r: finished.has_explicit_r,
                                    value,
                                    style_idx: finished.style_idx,
                                    shared_master_si: finished.shared_master_si,
                                    shared_slave_si: finished.shared_slave_si,
                                },
                            );
                        }
                    }

                    if active_row_depth == Some(depth) {
                        active_row_depth = None;
                    }
                    if sheet_data_depth == Some(depth) {
                        if let Some(start) = sheet_data_start.take() {
                            sheet_data_span = Some((start, ev_end));
                        }
                        sheet_data_depth = None;
                    }
                    if let Some((dim_d, dim_start, dim_pref, dim_xmlns)) = dimension_active.as_ref()
                        && *dim_d == depth
                    {
                        dimension_span =
                            Some((*dim_start, ev_end, dim_pref.clone(), dim_xmlns.clone()));
                        dimension_active = None;
                    }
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

    Ok(WorksheetLayout {
        is_worksheet,
        sml_prefix,
        sheet_data_xmlns,
        sheet_data_span,
        dimension_span,
        row_attrs,
        orig_cells,
    })
}

fn parse_row_start(
    e: &BytesStart<'_>,
    prev_row: u32,
    part: &str,
) -> Result<(u32, String), SheetsError> {
    let mut row_num: Option<u32> = None;
    let mut preserved = String::new();

    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        let key_str =
            std::str::from_utf8(attr.key.as_ref()).map_err(|err| xml_err(part, err.to_string()))?;
        let val = attr_value(&attr, part)?;
        if key_str == "r" {
            row_num = val.trim().parse::<u32>().ok();
        } else if key_str != "spans" {
            preserved.push(' ');
            preserved.push_str(key_str);
            preserved.push_str("=\"");
            escape_xml_attr(&mut preserved, &val);
            preserved.push('"');
        }
    }

    let resolved_row = row_num.unwrap_or_else(|| prev_row.saturating_add(1).max(1));
    Ok((resolved_row, preserved))
}

fn parse_cell_start(
    e: &BytesStart<'_>,
    current_row: u32,
    prev_col: u32,
    part: &str,
) -> Result<(CellRef, bool, Option<String>, Option<u32>), SheetsError> {
    let mut ref_attr: Option<String> = None;
    let mut type_attr: Option<String> = None;
    let mut style_attr: Option<u32> = None;

    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        if attr.key.prefix().is_some() {
            continue;
        }
        match attr.key.local_name().as_ref() {
            b"r" => ref_attr = Some(attr_value(&attr, part)?),
            b"t" => type_attr = Some(attr_value(&attr, part)?),
            b"s" => style_attr = attr_value(&attr, part)?.trim().parse::<u32>().ok(),
            _ => {}
        }
    }

    let (cell_ref, has_explicit_r) = match ref_attr {
        Some(raw) if !raw.trim().is_empty() => (CellRef::parse(raw.trim())?, true),
        _ => (
            CellRef::new(prev_col.saturating_add(1), current_row.max(1))?,
            false,
        ),
    };
    Ok((cell_ref, has_explicit_r, type_attr, style_attr))
}

fn handle_cell_child_start(
    cell: &mut ActiveCell,
    e: &BytesStart<'_>,
    depth: usize,
    part: &str,
) -> Result<(), SheetsError> {
    if cell.skip_rph_depth.is_some() {
        return Ok(());
    }
    let local = e.local_name();
    if depth == cell.depth + 1 {
        match local.as_ref() {
            b"f" => {
                cell.has_formula = true;
                cell.in_f_depth = Some(depth);
                inspect_formula_attrs(e, cell, part)?;
            }
            b"v" => {
                cell.has_value = true;
                cell.in_v_depth = Some(depth);
            }
            b"is" => {
                cell.in_is_depth = Some(depth);
            }
            _ => {}
        }
    } else if let Some(is_d) = cell.in_is_depth {
        if depth == is_d + 1 {
            match local.as_ref() {
                b"t" => cell.in_is_t_depth = Some(depth),
                b"r" => cell.in_is_r_depth = Some(depth),
                b"rPh" => cell.skip_rph_depth = Some(depth),
                _ => {}
            }
        } else if cell.in_is_r_depth.is_some_and(|r_d| depth == r_d + 1) && local.as_ref() == b"t" {
            cell.in_is_t_depth = Some(depth);
        }
    }
    Ok(())
}

fn inspect_formula_attrs(
    e: &BytesStart<'_>,
    cell: &mut ActiveCell,
    part: &str,
) -> Result<(), SheetsError> {
    let mut is_shared = false;
    let mut has_ref = false;
    let mut si: Option<u32> = None;

    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| xml_err(part, err.to_string()))?;
        if attr.key.prefix().is_some() {
            continue;
        }
        match attr.key.local_name().as_ref() {
            b"t" if attr_value(&attr, part)? == "shared" => is_shared = true,
            b"ref" => has_ref = true,
            b"si" => si = attr_value(&attr, part)?.trim().parse::<u32>().ok(),
            _ => {}
        }
    }

    if is_shared && let Some(shared_idx) = si {
        if has_ref {
            cell.shared_master_si = Some(shared_idx);
        } else {
            cell.shared_slave_si = Some(shared_idx);
        }
    }
    Ok(())
}

fn push_cell_text(cell: &mut ActiveCell, text: &str) {
    if cell.in_f_depth.is_some() {
        cell.formula_text.push_str(text);
    } else if cell.in_v_depth.is_some() {
        cell.value_text.push_str(text);
    } else if cell.in_is_t_depth.is_some() {
        cell.inline_text.push_str(text);
    }
}

fn finalize_cell_value(cell: &ActiveCell, shared_strings: &[String]) -> CellValue {
    let cell_type = cell.cell_type.as_deref().unwrap_or("n");

    if cell.has_formula {
        let cached = if cell.has_value {
            parse_cached_value(cell_type, &cell.value_text, shared_strings).map(Box::new)
        } else {
            None
        };
        return CellValue::Formula {
            expression: cell.formula_text.clone(),
            cached,
        };
    }

    match cell_type {
        "inlineStr" => CellValue::Text(cell.inline_text.clone()),
        "s" => {
            if !cell.has_value {
                return CellValue::Empty;
            }
            let idx = cell.value_text.trim().parse::<usize>().ok();
            let resolved = idx
                .and_then(|i| shared_strings.get(i))
                .cloned()
                .unwrap_or_default();
            CellValue::Text(resolved)
        }
        "str" | "d" => {
            if !cell.has_value {
                CellValue::Empty
            } else {
                CellValue::Text(cell.value_text.clone())
            }
        }
        "b" => {
            if !cell.has_value {
                CellValue::Empty
            } else {
                CellValue::Bool(parse_excel_bool(&cell.value_text))
            }
        }
        "e" => {
            if !cell.has_value {
                CellValue::Empty
            } else {
                CellValue::Error(cell.value_text.trim().to_owned())
            }
        }
        _ => {
            if !cell.has_value {
                return CellValue::Empty;
            }
            let trimmed = cell.value_text.trim();
            if trimmed.is_empty() {
                return CellValue::Empty;
            }
            match trimmed
                .parse::<f64>()
                .ok()
                .and_then(|n| normalize_finite(n).ok())
            {
                Some(n) => CellValue::Number(n),
                None => CellValue::Text(cell.value_text.clone()),
            }
        }
    }
}

fn parse_cached_value(
    cell_type: &str,
    raw_v: &str,
    shared_strings: &[String],
) -> Option<CachedValue> {
    match cell_type {
        "str" | "d" => Some(CachedValue::Text(raw_v.to_owned())),
        "s" => {
            let idx = raw_v.trim().parse::<usize>().ok()?;
            let s = shared_strings.get(idx).cloned().unwrap_or_default();
            Some(CachedValue::Text(s))
        }
        "b" => {
            let trimmed = raw_v.trim();
            (!trimmed.is_empty()).then(|| CachedValue::Bool(parse_excel_bool(trimmed)))
        }
        "e" => {
            let trimmed = raw_v.trim();
            (!trimmed.is_empty()).then(|| CachedValue::Error(trimmed.to_owned()))
        }
        _ => {
            let trimmed = raw_v.trim();
            if trimmed.is_empty() {
                return None;
            }
            match trimmed
                .parse::<f64>()
                .ok()
                .and_then(|n| normalize_finite(n).ok())
            {
                Some(n) => Some(CachedValue::Number(n)),
                None => Some(CachedValue::Text(raw_v.to_owned())),
            }
        }
    }
}

fn parse_excel_bool(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
}
