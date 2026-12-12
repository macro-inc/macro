//! Surgical SpreadsheetML `<sheetData>` and `<dimension>` serializer/rewriter.

use std::collections::{BTreeMap, HashSet};

use crate::error::SheetsError;
use crate::schema::StoredCell;
use crate::types::{
    CachedValue, CellRef, CellValue, SML_NS, SML_NS_STRICT, format_excel_number, normalize_finite,
};
use crate::xml_ops::worksheet::{OriginalCell, scan_worksheet};
use crate::xml_ops::{escape_xml_text, qualified, splice_spans, xml_err};

/// Returns minimal valid ECMA-376 worksheet XML for a newly added blank sheet.
pub fn blank_worksheet_xml(strict_ooxml: bool) -> String {
    let ns = if strict_ooxml { SML_NS_STRICT } else { SML_NS };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="{ns}"><sheetData/></worksheet>"#
    )
}

/// Surgically rewrites ONLY `<sheetData>` (and `<dimension ref="..."/>` if present) in `raw_xml`,
/// emitting untouched cells verbatim and serializing edited/new cells in strict `(row, col)` order.
pub(crate) fn rewrite_worksheet_xml(
    raw_xml: &str,
    shared_strings: &[String],
    current_cells: &BTreeMap<CellRef, StoredCell>,
    part: &str,
) -> Result<String, SheetsError> {
    let layout = scan_worksheet(raw_xml, shared_strings, part)?;
    let (sd_start, sd_end) = layout
        .sheet_data_span
        .ok_or_else(|| xml_err(part, "worksheet missing <sheetData> element"))?;

    // Detect any shared-formula master cells whose formula was modified or cleared so
    // untouched slave cells referencing that `si` are degraded safely to cached values.
    let mut broken_shared_sis: HashSet<u32> = HashSet::new();
    for (cell_ref, orig) in &layout.orig_cells {
        if let Some(si) = orig.shared_master_si {
            let unchanged = current_cells
                .get(cell_ref)
                .is_some_and(|cur| cur.value == orig.value && cur.style_idx == orig.style_idx);
            if !unchanged {
                broken_shared_sis.insert(si);
            }
        }
    }

    // Group emitted cell XML fragments by row in strict ascending (row, col) order.
    let mut rows_out: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let mut bounds: Option<(u32, u32, u32, u32)> = None;

    // 1. Collect all cells to emit: current non-empty cells + untouched originally-empty styled cells.
    let mut all_refs: BTreeMap<CellRef, Option<&StoredCell>> = BTreeMap::new();
    for (cell_ref, orig) in &layout.orig_cells {
        if orig.value.is_empty() && !current_cells.contains_key(cell_ref) {
            all_refs.insert(*cell_ref, None);
        }
    }
    for (cell_ref, stored) in current_cells {
        if !stored.value.is_empty() {
            all_refs.insert(*cell_ref, Some(stored));
        }
    }

    for (cell_ref, maybe_stored) in all_refs {
        let cell_xml = match maybe_stored {
            None => layout
                .orig_cells
                .get(&cell_ref)
                .map_or_else(String::new, |orig| emit_orig_cell(orig, cell_ref)),
            Some(stored) => {
                if let Some(orig) = layout.orig_cells.get(&cell_ref) {
                    let slave_broken = orig
                        .shared_slave_si
                        .is_some_and(|si| broken_shared_sis.contains(&si));
                    if !slave_broken
                        && orig.value == stored.value
                        && orig.style_idx == stored.style_idx
                    {
                        emit_orig_cell(orig, cell_ref)
                    } else if slave_broken && orig.value == stored.value {
                        let effective_style = stored.style_idx.or(orig.style_idx);
                        match &stored.value {
                            CellValue::Formula {
                                cached: Some(cached),
                                ..
                            } => {
                                let fallback_val = cached_to_cell_value(cached);
                                serialize_cell(
                                    &layout.sml_prefix,
                                    cell_ref,
                                    &fallback_val,
                                    effective_style,
                                )?
                            }
                            _ => match effective_style {
                                Some(s) => {
                                    let c_tag = qualified(&layout.sml_prefix, "c");
                                    format!(r#"<{c_tag} r="{cell_ref}" s="{s}"/>"#)
                                }
                                None => String::new(),
                            },
                        }
                    } else {
                        serialize_cell(
                            &layout.sml_prefix,
                            cell_ref,
                            &stored.value,
                            stored.style_idx.or(orig.style_idx),
                        )?
                    }
                } else {
                    serialize_cell(
                        &layout.sml_prefix,
                        cell_ref,
                        &stored.value,
                        stored.style_idx,
                    )?
                }
            }
        };

        if !cell_xml.is_empty() {
            update_bounds(&mut bounds, cell_ref);
            rows_out.entry(cell_ref.row()).or_default().push(cell_xml);
        }
    }

    // Preserve rows carrying explicit row attributes (e.g. ht/customHeight/hidden/s),
    // even if all cells in that row were cleared.
    for (&row_num, attrs) in &layout.row_attrs {
        if !attrs.is_empty() {
            rows_out.entry(row_num).or_default();
        }
    }

    let rendered_sheet_data = render_sheet_data(
        &layout.sml_prefix,
        &layout.sheet_data_xmlns,
        &rows_out,
        &layout.row_attrs,
    );

    let mut replacements = vec![(sd_start, sd_end, rendered_sheet_data)];

    if let Some((dim_start, dim_end, dim_prefix, dim_xmlns)) = layout.dimension_span {
        let dim_ref = format_dimension_ref(bounds)?;
        let dim_tag = qualified(&dim_prefix, "dimension");
        replacements.push((
            dim_start,
            dim_end,
            format!(r#"<{dim_tag}{dim_xmlns} ref="{dim_ref}"/>"#),
        ));
    }

    Ok(splice_spans(raw_xml, &replacements))
}

/// Emits an untouched original `<c>` slice, injecting an explicit `r="A1"` attribute when
/// the source omitted `r` so clearing/modifying earlier cells in the row never shifts columns.
fn emit_orig_cell(orig: &OriginalCell, cell_ref: CellRef) -> String {
    if orig.has_explicit_r {
        return orig.raw_xml.clone();
    }
    let raw = orig.raw_xml.as_str();
    let Some(insert_at) = raw.find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
    else {
        return orig.raw_xml.clone();
    };
    let a1 = cell_ref.to_a1();
    let mut out = String::with_capacity(raw.len() + a1.len() + 5);
    out.push_str(&raw[..insert_at]);
    out.push_str(" r=\"");
    out.push_str(&a1);
    out.push('"');
    out.push_str(&raw[insert_at..]);
    out
}

fn cached_to_cell_value(cached: &CachedValue) -> CellValue {
    match cached {
        CachedValue::Number(n) => CellValue::Number(*n),
        CachedValue::Text(s) => CellValue::Text(s.clone()),
        CachedValue::Bool(b) => CellValue::Bool(*b),
        CachedValue::Error(e) => CellValue::Error(e.clone()),
    }
}

fn serialize_cell(
    sml_prefix: &str,
    cell_ref: CellRef,
    value: &CellValue,
    style_idx: Option<u32>,
) -> Result<String, SheetsError> {
    if value.is_empty() {
        return Ok(String::new());
    }

    let c_tag = qualified(sml_prefix, "c");
    let v_tag = qualified(sml_prefix, "v");
    let f_tag = qualified(sml_prefix, "f");
    let is_tag = qualified(sml_prefix, "is");
    let t_tag = qualified(sml_prefix, "t");

    let mut out = String::with_capacity(64);
    out.push('<');
    out.push_str(&c_tag);
    out.push_str(" r=\"");
    out.push_str(&cell_ref.to_a1());
    out.push('"');
    if let Some(s) = style_idx {
        out.push_str(" s=\"");
        out.push_str(&s.to_string());
        out.push('"');
    }

    match value {
        CellValue::Empty => return Ok(String::new()),
        CellValue::Number(n) => {
            let clean = normalize_finite(*n).map_err(SheetsError::NonFiniteNumber)?;
            out.push_str("><");
            out.push_str(&v_tag);
            out.push('>');
            out.push_str(&format_excel_number(clean));
            out.push_str("</");
            out.push_str(&v_tag);
            out.push('>');
        }
        CellValue::Bool(b) => {
            out.push_str(" t=\"b\"><");
            out.push_str(&v_tag);
            out.push('>');
            out.push(if *b { '1' } else { '0' });
            out.push_str("</");
            out.push_str(&v_tag);
            out.push('>');
        }
        CellValue::Error(err_str) => {
            out.push_str(" t=\"e\"><");
            out.push_str(&v_tag);
            out.push('>');
            escape_xml_text(&mut out, err_str);
            out.push_str("</");
            out.push_str(&v_tag);
            out.push('>');
        }
        CellValue::Text(text) => {
            out.push_str(" t=\"inlineStr\"><");
            out.push_str(&is_tag);
            out.push_str("><");
            out.push_str(&t_tag);
            if needs_xml_space_preserve(text) {
                out.push_str(" xml:space=\"preserve\"");
            }
            out.push('>');
            escape_xml_text(&mut out, text);
            out.push_str("</");
            out.push_str(&t_tag);
            out.push_str("></");
            out.push_str(&is_tag);
            out.push('>');
        }
        CellValue::Formula { expression, cached } => {
            let type_attr = match cached.as_deref() {
                None | Some(CachedValue::Number(_)) => None,
                Some(CachedValue::Text(_)) => Some("str"),
                Some(CachedValue::Bool(_)) => Some("b"),
                Some(CachedValue::Error(_)) => Some("e"),
            };
            if let Some(t) = type_attr {
                out.push_str(" t=\"");
                out.push_str(t);
                out.push('"');
            }
            out.push('>');

            out.push('<');
            out.push_str(&f_tag);
            if needs_xml_space_preserve(expression) {
                out.push_str(" xml:space=\"preserve\"");
            }
            out.push('>');
            escape_xml_text(&mut out, expression);
            out.push_str("</");
            out.push_str(&f_tag);
            out.push('>');

            if let Some(cached_val) = cached.as_deref() {
                out.push('<');
                out.push_str(&v_tag);
                out.push('>');
                match cached_val {
                    CachedValue::Number(n) => {
                        let clean = normalize_finite(*n).map_err(SheetsError::NonFiniteNumber)?;
                        out.push_str(&format_excel_number(clean));
                    }
                    CachedValue::Text(s) => escape_xml_text(&mut out, s),
                    CachedValue::Bool(b) => out.push(if *b { '1' } else { '0' }),
                    CachedValue::Error(e) => escape_xml_text(&mut out, e),
                }
                out.push_str("</");
                out.push_str(&v_tag);
                out.push('>');
            }
        }
    }

    out.push_str("</");
    out.push_str(&c_tag);
    out.push('>');
    Ok(out)
}

fn needs_xml_space_preserve(text: &str) -> bool {
    text.starts_with(char::is_whitespace)
        || text.ends_with(char::is_whitespace)
        || text.contains(['\n', '\r', '\t'])
}

fn render_sheet_data(
    sml_prefix: &str,
    xmlns_attrs: &str,
    rows: &BTreeMap<u32, Vec<String>>,
    row_attrs: &BTreeMap<u32, String>,
) -> String {
    let sd_tag = qualified(sml_prefix, "sheetData");
    if rows.is_empty() {
        return format!("<{sd_tag}{xmlns_attrs}/>");
    }

    let row_tag = qualified(sml_prefix, "row");
    let mut out = String::with_capacity(rows.len() * 96 + xmlns_attrs.len() + 32);
    out.push('<');
    out.push_str(&sd_tag);
    out.push_str(xmlns_attrs);
    out.push('>');

    for (&row_num, cells) in rows {
        let extra = row_attrs.get(&row_num).map_or("", String::as_str);
        if cells.is_empty() {
            out.push('<');
            out.push_str(&row_tag);
            out.push_str(" r=\"");
            out.push_str(&row_num.to_string());
            out.push('"');
            out.push_str(extra);
            out.push_str("/>");
        } else {
            out.push('<');
            out.push_str(&row_tag);
            out.push_str(" r=\"");
            out.push_str(&row_num.to_string());
            out.push('"');
            out.push_str(extra);
            out.push('>');
            for cell_xml in cells {
                out.push_str(cell_xml);
            }
            out.push_str("</");
            out.push_str(&row_tag);
            out.push('>');
        }
    }

    out.push_str("</");
    out.push_str(&sd_tag);
    out.push('>');
    out
}

fn update_bounds(bounds: &mut Option<(u32, u32, u32, u32)>, cell_ref: CellRef) {
    let col = cell_ref.col();
    let row = cell_ref.row();
    match bounds {
        None => *bounds = Some((col, row, col, row)),
        Some((min_c, min_r, max_c, max_r)) => {
            *min_c = (*min_c).min(col);
            *min_r = (*min_r).min(row);
            *max_c = (*max_c).max(col);
            *max_r = (*max_r).max(row);
        }
    }
}

fn format_dimension_ref(bounds: Option<(u32, u32, u32, u32)>) -> Result<String, SheetsError> {
    match bounds {
        None => Ok("A1".to_owned()),
        Some((min_c, min_r, max_c, max_r)) => {
            let start = CellRef::new(min_c, min_r)?;
            let end = CellRef::new(max_c, max_r)?;
            if start == end {
                Ok(start.to_a1())
            } else {
                Ok(format!("{start}:{end}"))
            }
        }
    }
}
