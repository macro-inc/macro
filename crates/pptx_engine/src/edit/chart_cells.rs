//! `setChartData` over the embedded workbook, as PowerPoint's Edit Data
//! works: the workbook is the chart's data, and the caches copy it.
//!
//! The series' formulas say where the data lives (series in rows or in
//! columns, anywhere on one sheet). An edit writes only the cells whose
//! value changed against what the chart showed, grows a range into the next
//! cells, puts a new series in the next free row or column, and then reads
//! every cache back from the cells. Untouched cells keep their formulas,
//! rich text, and styles; cells outside the chart's ranges (totals, notes)
//! stay as they are.

use super::chart::{self, SER_ORDER, import_chart_fragment, xml_text};
use super::chart_data::{
    cache_of, clone_series, format_code, next_series_index, number_text, trim_points,
};
use super::chart_sheet::{CellRef, CellValue, Sheet, SheetRange, formula, parse_range};
use super::ops::ChartSeriesData;
use crate::error::{Error, Result};
use crate::render::chart::numfmt;
use crate::xml::{NodeId, Ns, XmlDoc};

/// How far past the data a new series looks for a free row or column.
const MAX_LANE_SEARCH: u32 = 10_000;

/// How the data is laid out: one series per row, or one per column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    Rows,
    Columns,
}

impl Axis {
    /// The cell `k` steps further along a series.
    fn step(self, cell: CellRef, k: u32) -> Option<CellRef> {
        match self {
            Axis::Rows => CellRef::new(cell.col.checked_add(k)?, cell.row),
            Axis::Columns => CellRef::new(cell.col, cell.row.checked_add(k)?),
        }
    }

    /// The row (series in rows) or column (series in columns) of a cell.
    fn lane(self, cell: CellRef) -> u32 {
        match self {
            Axis::Rows => cell.row,
            Axis::Columns => cell.col,
        }
    }

    /// `cell` moved to another lane.
    fn to_lane(self, cell: CellRef, lane: u32) -> Option<CellRef> {
        match self {
            Axis::Rows => CellRef::new(cell.col, lane),
            Axis::Columns => CellRef::new(lane, cell.row),
        }
    }

    /// The axis a one-row or one-column line runs along, if it has two cells.
    fn of_line(cells: &[CellRef]) -> Option<Self> {
        match cells {
            [a, b, ..] if a.row == b.row => Some(Axis::Rows),
            [_, _, ..] => Some(Axis::Columns),
            _ => None,
        }
    }
}

/// Where one existing series' data lives, and what the chart showed for it.
struct Bound {
    node: NodeId,
    name_cell: Option<CellRef>,
    values: Vec<CellRef>,
    shown_name: Option<String>,
    shown_values: Vec<Option<f64>>,
}

/// The categories' cells, and what the chart showed for them.
struct Categories {
    cells: Vec<CellRef>,
    shown: Vec<Option<String>>,
    /// A multi-level reference: its labels can't be rewritten here.
    multi_level: bool,
}

/// The formula of a data reference (`c:tx`, `c:cat`, `c:val`).
fn formula_of(doc: &XmlDoc, data: NodeId) -> Option<String> {
    doc.children(data)
        .find_map(|r| doc.child(r, Ns::C, "f"))
        .map(|f| doc.text(f))
}

/// The cached points of a data reference by index (`ptCount` long).
fn shown_points(doc: &XmlDoc, data: NodeId) -> Vec<Option<String>> {
    let Some(cache) = cache_of(doc, data) else {
        return Vec::new();
    };
    let level = if doc.local(cache) == "multiLvlStrCache" {
        // The innermost level holds the labels the chart shows.
        match doc.children_named(cache, Ns::C, "lvl").next() {
            Some(l) => l,
            None => return Vec::new(),
        }
    } else {
        cache
    };
    let count = chart::child_int(doc, cache, "ptCount")
        .and_then(|c| usize::try_from(c).ok())
        .unwrap_or(0);
    let mut out = vec![None; count.min(super::chart_data::MAX_CATEGORIES)];
    for pt in doc.children_named(level, Ns::C, "pt") {
        let Some(i) = doc
            .attr_i64(pt, "idx")
            .and_then(|i| usize::try_from(i).ok())
        else {
            continue;
        };
        if let Some(slot) = out.get_mut(i) {
            *slot = doc.child(pt, Ns::C, "v").map(|v| doc.text(v));
        }
    }
    out
}

fn shown_numbers(doc: &XmlDoc, data: NodeId) -> Vec<Option<f64>> {
    shown_points(doc, data)
        .into_iter()
        .map(|p| {
            p.and_then(|t| t.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite())
        })
        .collect()
}

/// The sheet the chart's data lives on, when any series names one.
pub(crate) fn data_sheet(doc: &XmlDoc, plot: NodeId) -> Option<String> {
    chart::plot_series(doc, plot)
        .into_iter()
        .filter_map(|s| super::chart_data::first_formula(doc, s))
        .find_map(|f| parse_range(&f).map(|r| r.sheet))
}

/// A range on the data sheet, or why it can't be edited.
fn on_sheet(f: &str, sheet: &str, what: &str) -> Result<SheetRange> {
    let range = parse_range(f).ok_or_else(|| {
        Error::InvalidEdit(format!(
            "the chart's {what} (`{f}`) is not a range of one sheet, so its data can't be edited"
        ))
    })?;
    if !range.sheet.eq_ignore_ascii_case(sheet) {
        return Err(Error::InvalidEdit(format!(
            "the chart's data spans sheets `{sheet}` and `{}`",
            range.sheet
        )));
    }
    Ok(range)
}

fn bind_series(doc: &XmlDoc, ser: NodeId, index: usize, sheet: &str) -> Result<Bound> {
    let val = doc
        .child(ser, Ns::C, "val")
        .ok_or_else(|| Error::InvalidEdit(format!("series {index} has no values")))?;
    let f = formula_of(doc, val)
        .ok_or_else(|| Error::InvalidEdit(format!("series {index}'s values have no formula")))?;
    let values = on_sheet(&f, sheet, "values")?.line().ok_or_else(|| {
        Error::InvalidEdit(format!(
            "series {index}'s values (`{f}`) are not one row or one column"
        ))
    })?;
    let tx = doc.child(ser, Ns::C, "tx");
    let name_cell = match tx.and_then(|t| formula_of(doc, t)) {
        Some(f) => {
            let r = on_sheet(&f, sheet, "series name")?;
            (r.start == r.end).then_some(r.start)
        }
        None => None,
    };
    let shown_name = tx.and_then(|t| match doc.child(t, Ns::C, "v") {
        Some(v) => Some(doc.text(v)),
        None => shown_points(doc, t).into_iter().next().flatten(),
    });
    Ok(Bound {
        node: ser,
        name_cell,
        values,
        shown_name,
        shown_values: shown_numbers(doc, val),
    })
}

fn bind_categories(
    doc: &XmlDoc,
    series: &[NodeId],
    sheet: &str,
    axis: Axis,
) -> Result<Option<Categories>> {
    let Some((cat, f)) = series.iter().find_map(|&s| {
        let cat = doc.child(s, Ns::C, "cat")?;
        Some((cat, formula_of(doc, cat)?))
    }) else {
        return Ok(None);
    };
    let range = on_sheet(&f, sheet, "categories")?;
    let multi_level = doc.children(cat).any(|r| doc.local(r) == "multiLvlStrRef");
    let cells = match range.line() {
        Some(cells) if !multi_level => cells,
        _ => {
            // Several levels: the innermost (last) row or column holds the labels.
            let (a, b) = (range.start, range.end);
            match axis {
                Axis::Rows => (a.col..=b.col)
                    .map(|col| CellRef { col, row: b.row })
                    .collect(),
                Axis::Columns => (a.row..=b.row)
                    .map(|row| CellRef { col: b.col, row })
                    .collect(),
            }
        }
    };
    Ok(Some(Categories {
        cells,
        shown: shown_points(doc, cat),
        multi_level,
    }))
}

/// The axis the data runs along, from the first line with two cells.
fn axis_of(bound: &[Bound], categories_formula: Option<SheetRange>) -> Axis {
    if let Some(a) = bound.iter().find_map(|b| Axis::of_line(&b.values)) {
        return a;
    }
    if let Some(b) = bound.first()
        && let (Some(name), Some(v)) = (b.name_cell, b.values.first())
    {
        if name.row == v.row && name.col < v.col {
            return Axis::Rows;
        }
        if name.col == v.col && name.row < v.row {
            return Axis::Columns;
        }
    }
    categories_formula
        .and_then(|r| r.line())
        .and_then(|l| Axis::of_line(&l))
        .unwrap_or(Axis::Columns)
}

/// `cells` cut or grown (along `axis`) to `count`.
fn resize(cells: &[CellRef], count: usize, axis: Axis) -> Result<Vec<CellRef>> {
    // A line keeps its own direction; only a single cell takes the chart's.
    let axis = Axis::of_line(cells).unwrap_or(axis);
    let mut out: Vec<CellRef> = cells.iter().copied().take(count).collect();
    while out.len() < count {
        let last = *out
            .last()
            .ok_or_else(|| Error::InvalidEdit("a data range has no cells".into()))?;
        let next = axis
            .step(last, 1)
            .ok_or_else(|| Error::InvalidEdit("the chart's data runs off the sheet".into()))?;
        out.push(next);
    }
    Ok(out)
}

/// Fails when growing into `cell` would overwrite something: another
/// series' or the categories' cell, or any content (a formula without a
/// cached result included). Styled blank cells are free.
fn ensure_free(sheet: &Sheet, cell: CellRef, ours: &[CellRef]) -> Result<()> {
    if !ours.contains(&cell) && !sheet.occupied(cell) {
        return Ok(());
    }
    Err(Error::InvalidEdit(format!(
        "the chart's data would grow into {}, which holds other data",
        cell.a1()
    )))
}

/// Writes a label as Excel stores what is typed: a number when it reads as
/// one and shows the same way (`2013`, not `001`), else text.
fn write_label(sheet: &mut Sheet, cell: CellRef, label: &str) -> Result<()> {
    let number = label
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && numfmt::general(*v) == label);
    match number {
        Some(v) => sheet.set_number(cell, Some(v)),
        None => sheet.set_text(cell, label),
    }
}

/// A cache point.
fn point(i: usize, text: &str, format: Option<&str>) -> String {
    let f = format.map_or_else(String::new, |f| format!(" formatCode=\"{}\"", xml_text(f)));
    format!("<c:pt idx=\"{i}\"{f}><c:v>{}</c:v></c:pt>", xml_text(text))
}

/// Points `data` (`c:tx`, `c:cat`, `c:val`) at `formula` and replaces its
/// cache with `cache_xml`, keeping the reference's other children.
fn set_reference(
    doc: &mut XmlDoc,
    ser: NodeId,
    local: &str,
    reference: &str,
    formula: &str,
    cache_xml: &str,
) -> Result<()> {
    let data = doc.ensure_child(ser, Ns::C, local, SER_ORDER);
    let existing = doc.children(data).find(|&r| doc.local(r) == reference);
    let r = match existing {
        Some(r) => r,
        None => {
            for old in doc.children(data).collect::<Vec<_>>() {
                doc.detach(old);
            }
            let r = import_chart_fragment(doc, &format!("<c:{reference}><c:f/></c:{reference}>"))?;
            doc.append_child(data, r);
            r
        }
    };
    let f = doc.ensure_child(r, Ns::C, "f", &["f", "numCache", "strCache", "extLst"]);
    doc.set_text(f, &chart::clean_text(formula));
    let cache = import_chart_fragment(doc, cache_xml)?;
    let old_cache = doc
        .children(r)
        .find(|&c| matches!(doc.local(c), "numCache" | "strCache" | "multiLvlStrCache"));
    match old_cache {
        Some(old) => {
            doc.insert_before(old, cache);
            doc.detach(old);
        }
        None => doc.insert_in_order(r, cache, &["f", "numCache", "strCache", "extLst"]),
    }
    Ok(())
}

/// A string cache of the cells' shown text.
fn str_cache(sheet: &Sheet, cells: &[CellRef]) -> String {
    let points: String = cells
        .iter()
        .enumerate()
        .filter_map(|(i, &c)| sheet.display(c).map(|t| point(i, &t, None)))
        .collect();
    format!(
        "<c:strCache><c:ptCount val=\"{}\"/>{points}</c:strCache>",
        cells.len()
    )
}

/// A number cache of the cells' values; a point whose cell has another
/// format than the series carries its own.
fn num_cache(sheet: &Sheet, cells: &[CellRef], series_format: &str) -> String {
    let points: String = cells
        .iter()
        .enumerate()
        .filter_map(|(i, &c)| match sheet.value(c) {
            CellValue::Number(v) => {
                // A General cell shows the series' format, as PowerPoint draws it.
                let own = sheet
                    .format(c)
                    .filter(|f| *f != series_format && !f.eq_ignore_ascii_case("General"));
                Some(point(i, &number_text(v), own))
            }
            _ => None,
        })
        .collect();
    format!(
        "<c:numCache><c:formatCode>{}</c:formatCode><c:ptCount val=\"{}\"/>{points}</c:numCache>",
        xml_text(series_format),
        cells.len()
    )
}

/// The bounding block of some cells.
fn block(cells: &[CellRef]) -> Option<(CellRef, CellRef)> {
    let cols = cells.iter().map(|c| c.col);
    let rows = cells.iter().map(|c| c.row);
    Some((
        CellRef {
            col: cols.clone().min()?,
            row: rows.clone().min()?,
        },
        CellRef {
            col: cols.max()?,
            row: rows.max()?,
        },
    ))
}

/// The next lane past `after` where every cell of `template` (moved there)
/// is empty.
fn free_lane(sheet: &Sheet, axis: Axis, after: u32, template: &[CellRef]) -> Result<u32> {
    let mut lane = after.saturating_add(1);
    for _ in 0..MAX_LANE_SEARCH {
        let cells: Option<Vec<CellRef>> = template.iter().map(|&c| axis.to_lane(c, lane)).collect();
        let cells = cells
            .ok_or_else(|| Error::InvalidEdit("the chart's data runs off the sheet".into()))?;
        if cells.iter().all(|&c| !sheet.occupied(c)) {
            return Ok(lane);
        }
        lane = lane.saturating_add(1);
    }
    Err(Error::InvalidEdit(
        "the workbook has no free row or column for a new series".into(),
    ))
}

/// Rewrites `plot`'s data through the cells of `sheet` (named in its
/// formulas), then its caches from those cells.
pub(crate) fn rewrite(
    doc: &mut XmlDoc,
    plot: NodeId,
    sheet: &mut Sheet,
    sheet_name: &str,
    categories: &[String],
    series: &[ChartSeriesData],
) -> Result<()> {
    let existing = chart::plot_series(doc, plot);
    let bound = existing
        .iter()
        .enumerate()
        .map(|(i, &s)| bind_series(doc, s, i, sheet_name))
        .collect::<Result<Vec<_>>>()?;
    let sheet_written = existing
        .iter()
        .filter_map(|&s| super::chart_data::first_formula(doc, s))
        .find_map(|f| parse_range(&f))
        .map(|r| r.sheet_written)
        .ok_or_else(|| Error::InvalidEdit("the chart names no sheet".into()))?;
    let cat_range = existing.iter().find_map(|&s| {
        let cat = doc.child(s, Ns::C, "cat")?;
        parse_range(&formula_of(doc, cat)?)
    });
    let axis = axis_of(&bound, cat_range);
    let cats = bind_categories(doc, &existing, sheet_name, axis)?;
    let numeric_categories = existing.iter().any(|&s| {
        doc.child(s, Ns::C, "cat")
            .is_some_and(|c| doc.children(c).any(|r| doc.local(r) == "numRef"))
    });
    // Categories the chart holds itself (`c:strLit`) rather than in cells.
    let literal_categories = cats.is_none()
        && existing.iter().any(|&s| {
            doc.child(s, Ns::C, "cat").is_some_and(|c| {
                doc.children(c)
                    .any(|r| matches!(doc.local(r), "strLit" | "numLit"))
            })
        });
    let count = categories.len();

    // Every cell the chart reads today: growing into one of them is fine.
    let mut ours: Vec<CellRef> = bound
        .iter()
        .flat_map(|b| b.values.iter().copied().chain(b.name_cell))
        .collect();
    if let Some(c) = &cats {
        ours.extend(c.cells.iter().copied());
    }

    // Categories.
    let cat_cells = match &cats {
        Some(c) => {
            let cells = resize(&c.cells, count, axis)?;
            let changed = (0..count).any(|j| {
                c.shown.get(j).and_then(|s| s.as_deref()) != categories.get(j).map(String::as_str)
            });
            if c.multi_level && (changed || c.cells.len() != count) {
                return Err(Error::InvalidEdit(
                    "charts with multi-level categories keep their categories; edit the values only"
                        .into(),
                ));
            }
            for (j, &cell) in cells.iter().enumerate() {
                let label = categories.get(j).map(String::as_str).unwrap_or_default();
                let shown = c.shown.get(j).and_then(|s| s.as_deref());
                if j >= c.cells.len() {
                    ensure_free(sheet, cell, &ours)?;
                } else if shown == Some(label) {
                    continue;
                }
                write_label(sheet, cell, label)?;
            }
            Some(cells)
        }
        None => None,
    };

    // Existing series, by position.
    // (series, name cell, value cells, whether its name needs a literal).
    let mut targets: Vec<(NodeId, Option<CellRef>, Vec<CellRef>, bool)> = Vec::new();
    for (b, data) in bound.iter().zip(series) {
        let cells = resize(&b.values, count, axis)?;
        if let Some(cell) = b.name_cell
            && b.shown_name.as_deref() != Some(data.name.as_str())
        {
            sheet.set_text(cell, &data.name)?;
        }
        for (j, &cell) in cells.iter().enumerate() {
            let new = data.values.get(j).copied().flatten();
            if j >= b.values.len() {
                ensure_free(sheet, cell, &ours)?;
            } else if b.shown_values.get(j).copied().flatten() == new {
                continue;
            }
            sheet.set_number(cell, new)?;
        }
        let literal_name =
            b.name_cell.is_none() && b.shown_name.as_deref() != Some(data.name.as_str());
        targets.push((b.node, b.name_cell, cells, literal_name));
    }

    // New series: the next free row (or column) past the data.
    if series.len() > bound.len() {
        let template = bound
            .last()
            .ok_or_else(|| Error::InvalidEdit("the chart has no series".into()))?;
        let template_values = resize(&template.values, count, axis)?;
        let template_name = template.name_cell.or_else(|| {
            let first = template_values.first()?;
            match axis {
                Axis::Rows => first
                    .col
                    .checked_sub(1)
                    .and_then(|c| CellRef::new(c, first.row)),
                Axis::Columns => first
                    .row
                    .checked_sub(1)
                    .and_then(|r| CellRef::new(first.col, r)),
            }
        });
        let mut shape: Vec<CellRef> = template_values.clone();
        shape.extend(template_name);
        let mut lane = ours
            .iter()
            .chain(cat_cells.iter().flatten())
            .map(|&c| axis.lane(c))
            .max()
            .unwrap_or(0);
        let mut next_index = next_series_index(doc, plot)?;
        let mut anchor = existing.last().copied().unwrap_or(template.node);
        for data in series.iter().skip(bound.len()) {
            lane = free_lane(sheet, axis, lane, &shape)?;
            let moved = |c: CellRef| {
                axis.to_lane(c, lane)
                    .ok_or_else(|| Error::InvalidEdit("the chart's data runs off the sheet".into()))
            };
            let name_cell = template_name.map(moved).transpose()?;
            let cells = template_values
                .iter()
                .map(|&c| moved(c))
                .collect::<Result<Vec<_>>>()?;
            if let Some(cell) = name_cell {
                sheet.set_text(cell, &data.name)?;
            }
            for (j, &cell) in cells.iter().enumerate() {
                sheet.set_number(cell, data.values.get(j).copied().flatten())?;
            }
            let node = clone_series(doc, plot, template.node, next_index)?;
            doc.insert_after(anchor, node);
            anchor = node;
            next_index = next_index.saturating_add(1);
            targets.push((node, name_cell, cells, name_cell.is_none()));
        }
    }
    for b in bound.iter().skip(series.len()) {
        doc.detach(b.node);
    }
    // Cells the chart no longer reads (a removed series or category) are
    // emptied, keeping their style; nothing else on the sheet changes.
    let kept: Vec<CellRef> = targets
        .iter()
        .flat_map(|(_, name, cells, _)| cells.iter().copied().chain(*name))
        .chain(cat_cells.iter().flatten().copied())
        .collect();
    for &cell in &ours {
        if !kept.contains(&cell) && sheet.value(cell) != CellValue::Empty {
            sheet.set_number(cell, None)?;
        }
    }

    // A table over the data follows it (and may rename header cells).
    if let (Some(old), Some(new)) = (block(&ours), block(&kept)) {
        sheet.fit_tables(old, new)?;
    }

    // Caches, read back from the cells.
    for (i, (ser, name_cell, cells, literal_name)) in targets.iter().enumerate() {
        let name = series.get(i).map(|s| s.name.as_str()).unwrap_or_default();
        match name_cell {
            Some(cell) => {
                let f = formula(&sheet_written, &[*cell]).unwrap_or_default();
                set_reference(doc, *ser, "tx", "strRef", &f, &str_cache(sheet, &[*cell]))?;
            }
            None if *literal_name => {
                let tx = import_chart_fragment(
                    doc,
                    &format!("<c:tx><c:v>{}</c:v></c:tx>", xml_text(name)),
                )?;
                match doc.child(*ser, Ns::C, "tx") {
                    Some(old) => {
                        doc.insert_before(old, tx);
                        doc.detach(old);
                    }
                    None => doc.insert_in_order(*ser, tx, SER_ORDER),
                }
            }
            None => {}
        }
        if let (Some(cells), Some(c)) = (&cat_cells, &cats)
            && !c.multi_level
        {
            let f = formula(&sheet_written, cells).unwrap_or_default();
            // Numbers stay a number reference; a text label among them makes
            // the categories text.
            let numbers = cells
                .iter()
                .all(|&c| matches!(sheet.value(c), CellValue::Number(_) | CellValue::Empty));
            if numeric_categories && numbers {
                let code = doc
                    .child(*ser, Ns::C, "cat")
                    .and_then(|v| format_code(doc, v))
                    .unwrap_or_else(|| "General".into());
                set_reference(
                    doc,
                    *ser,
                    "cat",
                    "numRef",
                    &f,
                    &num_cache(sheet, cells, &code),
                )?;
            } else {
                set_reference(doc, *ser, "cat", "strRef", &f, &str_cache(sheet, cells))?;
            }
        } else if literal_categories {
            let points: String = categories
                .iter()
                .enumerate()
                .map(|(i, label)| point(i, label, None))
                .collect();
            let cat = import_chart_fragment(
                doc,
                &format!(
                    "<c:cat><c:strLit><c:ptCount val=\"{count}\"/>{points}</c:strLit></c:cat>"
                ),
            )?;
            match doc.child(*ser, Ns::C, "cat") {
                Some(old) => {
                    doc.insert_before(old, cat);
                    doc.detach(old);
                }
                None => doc.insert_in_order(*ser, cat, SER_ORDER),
            }
        }
        let code = doc
            .child(*ser, Ns::C, "val")
            .and_then(|v| format_code(doc, v))
            .unwrap_or_else(|| "General".into());
        let f = formula(&sheet_written, cells).unwrap_or_default();
        set_reference(
            doc,
            *ser,
            "val",
            "numRef",
            &f,
            &num_cache(sheet, cells, &code),
        )?;
    }
    trim_points(doc, plot, count);
    Ok(())
}
