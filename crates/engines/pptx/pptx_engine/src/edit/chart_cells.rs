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
use super::chart_data::{MAX_CATEGORIES, MAX_SERIES};
use super::chart_data::{
    cache_of, clone_series, format_code, next_series_index, number_text, trim_points,
};
use super::chart_sheet::{
    CellRef, CellValue, Sheet, SheetRange, formula, parse_cells, parse_range,
};
use super::ops::{
    ChartCellEdit, ChartCellResult, ChartCellValue, ChartDataRanges, ChartSeriesData,
    ChartSeriesRange,
};
use crate::chart::numfmt;
use crate::error::{Error, Result};
use crate::xml::{NodeId, Ns, XmlDoc};

/// How far past the data a new series looks for a free row or column.
const MAX_LANE_SEARCH: u32 = 10_000;
/// Most cells one `setChartCells` writes.
const MAX_CELL_EDITS: usize = 250_000;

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
    /// The plot element the series belongs to (`c:barChart`, `c:scatterChart`…).
    plot: NodeId,
    /// The values' element: `val`, or `yVal` for scatter and bubble series.
    values_tag: &'static str,
    name_cell: Option<CellRef>,
    values: Vec<CellRef>,
    /// Scatter and bubble x values (`c:xVal`).
    x: Option<Vec<CellRef>>,
    /// Bubble sizes (`c:bubbleSize`).
    sizes: Option<Vec<CellRef>>,
    shown_name: Option<String>,
    shown_values: Vec<Option<f64>>,
    shown_x: Vec<Option<f64>>,
    shown_sizes: Vec<Option<f64>>,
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
pub(crate) fn data_sheet(doc: &XmlDoc, area: NodeId) -> Option<String> {
    let series = chart::all_series(doc, area);
    // Values the chart holds itself (`c:numLit`) have no cells: such a chart
    // keeps its data in the chart, and edits rewrite that.
    let values_in_cells = series.iter().all(|&s| {
        ["val", "yVal"].iter().any(|tag| {
            doc.child(s, Ns::C, tag)
                .and_then(|d| formula_of(doc, d))
                .is_some()
        })
    });
    if !values_in_cells {
        return None;
    }
    series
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
    check_span(range.start, range.end, what, f)?;
    Ok(range)
}

/// Refuses a range longer than a chart can be, before its cells are listed.
fn check_span(start: CellRef, end: CellRef, what: &str, text: &str) -> Result<()> {
    let along = start.row.abs_diff(end.row).max(start.col.abs_diff(end.col)) as usize + 1;
    if along > MAX_CATEGORIES {
        return Err(Error::InvalidEdit(format!(
            "the chart's {what} (`{text}`) run longer than {MAX_CATEGORIES} cells"
        )));
    }
    Ok(())
}

/// The cells of one line-shaped role of a series (`c:xVal`, `c:bubbleSize`…),
/// `None` when the series has no such element or it names no cells.
fn role_line(
    doc: &XmlDoc,
    ser: NodeId,
    tag: &str,
    sheet: &str,
    what: &str,
) -> Result<Option<Vec<CellRef>>> {
    let Some(f) = doc.child(ser, Ns::C, tag).and_then(|d| formula_of(doc, d)) else {
        return Ok(None);
    };
    let line = on_sheet(&f, sheet, what)?.line().ok_or_else(|| {
        Error::InvalidEdit(format!(
            "the chart's {what} (`{f}`) are not one row or one column"
        ))
    })?;
    Ok(Some(line))
}

fn bind_series(doc: &XmlDoc, ser: NodeId, index: usize, sheet: &str) -> Result<Bound> {
    let plot = doc
        .parent(ser)
        .ok_or_else(|| Error::InvalidEdit("a series is detached".into()))?;
    let values_tag = if doc.child(ser, Ns::C, "yVal").is_some() {
        "yVal"
    } else {
        "val"
    };
    let val = doc
        .child(ser, Ns::C, values_tag)
        .ok_or_else(|| Error::InvalidEdit(format!("series {index} has no values")))?;
    let values = role_line(doc, ser, values_tag, sheet, "values")?
        .ok_or_else(|| Error::InvalidEdit(format!("series {index}'s values have no formula")))?;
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
        plot,
        values_tag,
        name_cell,
        values,
        x: role_line(doc, ser, "xVal", sheet, "x values")?,
        sizes: role_line(doc, ser, "bubbleSize", sheet, "bubble sizes")?,
        shown_name,
        shown_values: shown_numbers(doc, val),
        shown_x: doc
            .child(ser, Ns::C, "xVal")
            .map(|d| shown_numbers(doc, d))
            .unwrap_or_default(),
        shown_sizes: doc
            .child(ser, Ns::C, "bubbleSize")
            .map(|d| shown_numbers(doc, d))
            .unwrap_or_default(),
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
    // One category range is written to every series: plots that read
    // different ones would all end up reading the first.
    for &s in series {
        let Some(other) = doc.child(s, Ns::C, "cat").and_then(|c| formula_of(doc, c)) else {
            continue;
        };
        let same = parse_range(&other).is_some_and(|r| {
            (r.start, r.end) == (range.start, range.end)
                && r.sheet.eq_ignore_ascii_case(&range.sheet)
        });
        if !same {
            return Err(Error::InvalidEdit(format!(
                "the chart's series read different categories (`{f}` and `{other}`), so its data can't be edited here"
            )));
        }
    }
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

/// Where a chart's data lives, read from its formulas.
struct Binding {
    bound: Vec<Bound>,
    /// The sheet as the formulas write it.
    sheet_written: String,
    axis: Axis,
    cats: Option<Categories>,
    /// The category formula as written (a block for multi-level ones).
    cat_range: Option<SheetRange>,
    numeric_categories: bool,
    /// The chart holds its categories itself (`c:strLit`), not in cells.
    literal_categories: bool,
}

impl Binding {
    /// Every cell the chart reads.
    fn cells(&self) -> Vec<CellRef> {
        let mut out: Vec<CellRef> = self
            .bound
            .iter()
            .flat_map(|b| {
                b.values
                    .iter()
                    .chain(b.x.iter().flatten())
                    .chain(b.sizes.iter().flatten())
                    .copied()
                    .chain(b.name_cell)
            })
            .collect();
        if let Some(c) = &self.cats {
            out.extend(c.cells.iter().copied());
        }
        out
    }

    fn multi_level(&self) -> bool {
        self.cats.as_ref().is_some_and(|c| c.multi_level)
    }
}

/// Binds every series of the plot area (all its plots, so a combination
/// chart binds as one table).
fn bind(doc: &XmlDoc, area: NodeId, sheet_name: &str) -> Result<Binding> {
    let existing = chart::all_series(doc, area);
    let mut bound = Vec::with_capacity(existing.len());
    let mut total = 0usize;
    for (i, &s) in existing.iter().enumerate() {
        let b = bind_series(doc, s, i, sheet_name)?;
        // Many series can read the same long range: the cells they list
        // together stay bounded too.
        total += b.values.len()
            + b.x.as_ref().map_or(0, Vec::len)
            + b.sizes.as_ref().map_or(0, Vec::len);
        if total > MAX_CELL_EDITS {
            return Err(Error::InvalidEdit(format!(
                "the chart reads more than {MAX_CELL_EDITS} cells"
            )));
        }
        bound.push(b);
    }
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
    let axis = axis_of(&bound, cat_range.clone());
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
    Ok(Binding {
        bound,
        sheet_written,
        axis,
        cats,
        cat_range,
        numeric_categories,
        literal_categories,
    })
}

/// A range as the outline and `setChartCells` write it (`B1:L1`, `A2`).
fn a1_range(cells: &[CellRef]) -> Option<String> {
    let (first, last) = (cells.first()?, cells.last()?);
    Some(if first == last {
        first.a1()
    } else {
        format!("{}:{}", first.a1(), last.a1())
    })
}

/// The sheet a chart's data lives on and where, for the outline; `None`
/// when its formulas don't name one sheet's rows or columns.
pub(crate) fn data_ranges(doc: &XmlDoc, area: NodeId) -> Option<(String, ChartDataRanges)> {
    let sheet = data_sheet(doc, area)?;
    let b = bind(doc, area, &sheet).ok()?;
    let categories = match (&b.cats, &b.cat_range) {
        (Some(c), Some(r)) if c.multi_level => Some(format!("{}:{}", r.start.a1(), r.end.a1())),
        (Some(c), _) => a1_range(&c.cells),
        (None, _) => None,
    };
    let series = b
        .bound
        .iter()
        .map(|s| {
            Some(ChartSeriesRange {
                name: s.name_cell.map(CellRef::a1),
                values: a1_range(&s.values)?,
                x: s.x.as_deref().and_then(a1_range),
                sizes: s.sizes.as_deref().and_then(a1_range),
                series: None,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some((sheet, ChartDataRanges { categories, series }))
}

/// One series as the caches will read it.
struct Target {
    node: NodeId,
    plot: NodeId,
    values_tag: &'static str,
    name_cell: Option<CellRef>,
    values: Vec<CellRef>,
    x: Option<Vec<CellRef>>,
    sizes: Option<Vec<CellRef>>,
    /// A name the chart holds itself, when it changed.
    literal_name: Option<String>,
}

/// Reads every cache of `targets` back from the cells.
fn write_caches(
    doc: &mut XmlDoc,
    sheet: &Sheet,
    b: &Binding,
    targets: &[Target],
    cat_cells: Option<&[CellRef]>,
    literal_labels: Option<&[String]>,
) -> Result<()> {
    let count = cat_cells
        .map(<[CellRef]>::len)
        .or_else(|| targets.first().map(|t| t.values.len()))
        .unwrap_or(0);
    for t in targets {
        match (t.name_cell, &t.literal_name) {
            (Some(cell), _) => {
                let f = formula(&b.sheet_written, &[cell]).unwrap_or_default();
                set_reference(doc, t.node, "tx", "strRef", &f, &str_cache(sheet, &[cell]))?;
            }
            (None, Some(name)) => {
                let tx = import_chart_fragment(
                    doc,
                    &format!("<c:tx><c:v>{}</c:v></c:tx>", xml_text(name)),
                )?;
                match doc.child(t.node, Ns::C, "tx") {
                    Some(old) => {
                        doc.insert_before(old, tx);
                        doc.detach(old);
                    }
                    None => doc.insert_in_order(t.node, tx, SER_ORDER),
                }
            }
            (None, None) => {}
        }
        // A scatter or bubble series reads x values, not categories: the
        // chart's categories belong to its other plots.
        let categorized = !matches!(doc.local(t.plot), "scatterChart" | "bubbleChart");
        if let Some(cells) = cat_cells.filter(|_| categorized)
            && !b.multi_level()
        {
            let f = formula(&b.sheet_written, cells).unwrap_or_default();
            // Numbers stay a number reference; a text label among them makes
            // the categories text.
            let numbers = cells
                .iter()
                .all(|&c| matches!(sheet.value(c), CellValue::Number(_) | CellValue::Empty));
            if b.numeric_categories && numbers {
                let code = doc
                    .child(t.node, Ns::C, "cat")
                    .and_then(|v| format_code(doc, v))
                    .unwrap_or_else(|| "General".into());
                let cache = num_cache(sheet, cells, &code);
                set_reference(doc, t.node, "cat", "numRef", &f, &cache)?;
            } else {
                set_reference(doc, t.node, "cat", "strRef", &f, &str_cache(sheet, cells))?;
            }
        } else if let (true, true, Some(range)) = (categorized, b.multi_level(), &b.cat_range) {
            refresh_levels(doc, sheet, t.node, range, b.axis)?;
        } else if let Some(labels) = literal_labels.filter(|_| categorized && b.literal_categories)
        {
            let points: String = labels
                .iter()
                .enumerate()
                .map(|(i, label)| point(i, label, None))
                .collect();
            let cat = import_chart_fragment(
                doc,
                &format!(
                    "<c:cat><c:strLit><c:ptCount val=\"{}\"/>{points}</c:strLit></c:cat>",
                    labels.len()
                ),
            )?;
            match doc.child(t.node, Ns::C, "cat") {
                Some(old) => {
                    doc.insert_before(old, cat);
                    doc.detach(old);
                }
                None => doc.insert_in_order(t.node, cat, SER_ORDER),
            }
        }
        write_numbers(doc, sheet, b, t.node, t.values_tag, &t.values)?;
        if let Some(x) = &t.x {
            // Text x values (Excel draws them as 1, 2, 3…) keep a string cache.
            let text = doc
                .child(t.node, Ns::C, "xVal")
                .is_some_and(|d| doc.children(d).any(|r| doc.local(r) == "strRef"));
            if text {
                let f = formula(&b.sheet_written, x).unwrap_or_default();
                set_reference(doc, t.node, "xVal", "strRef", &f, &str_cache(sheet, x))?;
            } else {
                write_numbers(doc, sheet, b, t.node, "xVal", x)?;
            }
        }
        if let Some(sizes) = &t.sizes {
            write_numbers(doc, sheet, b, t.node, "bubbleSize", sizes)?;
        }
    }
    let mut plots: Vec<NodeId> = targets.iter().map(|t| t.plot).collect();
    plots.dedup();
    for plot in plots {
        trim_points(doc, plot, count);
    }
    Ok(())
}

/// Reads a multi-level category cache's labels back from its cells, level
/// by level (the innermost, the range's last row or column, first),
/// keeping its range and hierarchy.
fn refresh_levels(
    doc: &mut XmlDoc,
    sheet: &Sheet,
    ser: NodeId,
    range: &SheetRange,
    axis: Axis,
) -> Result<()> {
    let Some(cache) = doc
        .child(ser, Ns::C, "cat")
        .and_then(|c| doc.child(c, Ns::C, "multiLvlStrRef"))
        .and_then(|r| doc.child(r, Ns::C, "multiLvlStrCache"))
    else {
        return Ok(());
    };
    let levels: Vec<NodeId> = doc.children_named(cache, Ns::C, "lvl").collect();
    let (a, b) = (range.start, range.end);
    for (k, &lvl) in levels.iter().enumerate() {
        let k = u32::try_from(k).unwrap_or(u32::MAX);
        let cells: Vec<CellRef> = match axis {
            Axis::Rows => match b.row.checked_sub(k).filter(|&r| r >= a.row) {
                Some(row) => (a.col..=b.col).map(|col| CellRef { col, row }).collect(),
                None => break,
            },
            Axis::Columns => match b.col.checked_sub(k).filter(|&c| c >= a.col) {
                Some(col) => (a.row..=b.row).map(|row| CellRef { col, row }).collect(),
                None => break,
            },
        };
        let old: Vec<NodeId> = doc.children_named(lvl, Ns::C, "pt").collect();
        for pt in old {
            doc.detach(pt);
        }
        let ext = doc.child(lvl, Ns::C, "extLst");
        for (i, &cell) in cells.iter().enumerate() {
            let Some(text) = sheet.display(cell).filter(|t| !t.is_empty()) else {
                continue;
            };
            let pt = import_chart_fragment(doc, &point(i, &text, None))?;
            match ext {
                Some(e) => doc.insert_before(e, pt),
                None => doc.append_child(lvl, pt),
            }
        }
    }
    Ok(())
}

/// Points a numeric role (`val`, `yVal`, `xVal`, `bubbleSize`) at `cells`
/// and caches their numbers in its existing format.
fn write_numbers(
    doc: &mut XmlDoc,
    sheet: &Sheet,
    b: &Binding,
    ser: NodeId,
    tag: &str,
    cells: &[CellRef],
) -> Result<()> {
    let code = doc
        .child(ser, Ns::C, tag)
        .and_then(|v| format_code(doc, v))
        .unwrap_or_else(|| "General".into());
    let f = formula(&b.sheet_written, cells).unwrap_or_default();
    let cache = num_cache(sheet, cells, &code);
    set_reference(doc, ser, tag, "numRef", &f, &cache)
}

/// Empties the cells the chart read before and no longer reads (a removed
/// series or category), then moves a table over the data with it.
fn release_cells(sheet: &mut Sheet, before: &[CellRef], after: &[CellRef]) -> Result<()> {
    for &cell in before {
        if !after.contains(&cell) && sheet.value(cell) != CellValue::Empty {
            sheet.set_number(cell, None)?;
        }
    }
    if let (Some(old), Some(new)) = (block(before), block(after)) {
        sheet.fit_tables(old, new)?;
    }
    Ok(())
}

/// Every cell `targets` and the categories read.
fn target_cells(targets: &[Target], cat_cells: Option<&[CellRef]>) -> Vec<CellRef> {
    targets
        .iter()
        .flat_map(|t| {
            t.values
                .iter()
                .chain(t.x.iter().flatten())
                .chain(t.sizes.iter().flatten())
                .copied()
                .chain(t.name_cell)
        })
        .chain(cat_cells.into_iter().flatten().copied())
        .collect()
}

/// Writes one numeric line of a series (values, x values or sizes) grown or
/// cut to `cells`: only the cells whose number differs from what the chart
/// showed, and every grown cell, which must be free. `new` of `None` keeps
/// the line's numbers and leaves grown cells empty.
fn write_line(
    sheet: &mut Sheet,
    old: &[CellRef],
    cells: &[CellRef],
    shown: &[Option<f64>],
    new: Option<&[Option<f64>]>,
    ours: &[CellRef],
) -> Result<()> {
    for (j, &cell) in cells.iter().enumerate() {
        let grown = j >= old.len();
        let value = match new {
            Some(values) => values.get(j).copied().flatten(),
            None if grown => None,
            None => continue,
        };
        if grown {
            ensure_free(sheet, cell, ours)?;
        } else if shown.get(j).copied().flatten() == value {
            continue;
        }
        sheet.set_number(cell, value)?;
    }
    Ok(())
}

/// Writes `from`'s value (not its formula) into `to`.
fn copy_value(sheet: &mut Sheet, from: CellRef, to: CellRef) -> Result<()> {
    match sheet.value(from) {
        CellValue::Number(v) => sheet.set_number(to, Some(v)),
        CellValue::Empty => sheet.set_number(to, None),
        CellValue::Text(t) | CellValue::Error(t) => sheet.set_text(to, &t),
        CellValue::Bool(b) => sheet.set_text(to, if b { "TRUE" } else { "FALSE" }),
    }
}

/// Grows or cuts an existing series' x values or sizes to `count` and writes
/// the new numbers; a series without that role refuses them.
#[expect(
    clippy::too_many_arguments,
    reason = "one role of one series, all needed"
)]
fn role_rewrite(
    sheet: &mut Sheet,
    line: &Option<Vec<CellRef>>,
    shown: &[Option<f64>],
    new: Option<&[Option<f64>]>,
    count: usize,
    axis: Axis,
    ours: &[CellRef],
    what: &str,
) -> Result<Option<Vec<CellRef>>> {
    let Some(old) = line else {
        return match new {
            Some(_) => Err(Error::InvalidEdit(format!(
                "this chart's series have no {what}"
            ))),
            None => Ok(None),
        };
    };
    let cells = resize(old, count, axis)?;
    write_line(sheet, old, &cells, shown, new, ours)?;
    Ok(Some(cells))
}

/// The smallest shift (in rows for series in rows, in columns otherwise)
/// from `from` on that puts every cell of `shape` on free cells.
fn free_shift(sheet: &Sheet, axis: Axis, from: u32, shape: &[CellRef]) -> Result<u32> {
    let mut shift = from;
    for _ in 0..MAX_LANE_SEARCH {
        let cells: Option<Vec<CellRef>> = shape
            .iter()
            .map(|&c| axis.to_lane(c, axis.lane(c).checked_add(shift)?))
            .collect();
        let cells = cells
            .ok_or_else(|| Error::InvalidEdit("the chart's data runs off the sheet".into()))?;
        if cells.iter().all(|&c| !sheet.occupied(c)) {
            return Ok(shift);
        }
        shift = shift.saturating_add(1);
    }
    Err(Error::InvalidEdit(
        "the workbook has no free row or column for a new series".into(),
    ))
}

/// Rewrites the chart's data (every plot) through the cells of `sheet` (named in its
/// formulas), then its caches from those cells.
pub(crate) fn rewrite(
    doc: &mut XmlDoc,
    area: NodeId,
    sheet: &mut Sheet,
    sheet_name: &str,
    categories: &[String],
    series: &[ChartSeriesData],
) -> Result<()> {
    let b = bind(doc, area, sheet_name)?;
    let plot = b
        .bound
        .last()
        .map(|t| t.plot)
        .ok_or_else(|| Error::InvalidEdit("the chart has no series".into()))?;
    let axis = b.axis;
    let count = categories.len();
    // Every cell the chart reads today: growing into one of them is fine.
    let ours = b.cells();

    // Categories.
    let cat_cells = match &b.cats {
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

    // Series that share x cells write them once: their requests must agree.
    // The values each shared line holds once written, for new series too.
    let mut shared_lines: Vec<(&Vec<CellRef>, &Vec<Option<f64>>)> = Vec::new();
    for (bs, data) in b.bound.iter().zip(series) {
        let (Some(line), Some(given)) = (&bs.x, &data.x) else {
            continue;
        };
        match shared_lines.iter().find(|(l, _)| *l == line) {
            Some((_, other)) if *other != given => {
                return Err(Error::InvalidEdit(
                    "series that share x values need the same x values".into(),
                ));
            }
            Some(_) => {}
            None => shared_lines.push((line, given)),
        }
    }

    // Existing series, by position.
    let mut targets: Vec<Target> = Vec::new();
    for (bs, data) in b.bound.iter().zip(series) {
        let cells = resize(&bs.values, count, axis)?;
        if let Some(cell) = bs.name_cell
            && bs.shown_name.as_deref() != Some(data.name.as_str())
        {
            sheet.set_text(cell, &data.name)?;
        }
        write_line(
            sheet,
            &bs.values,
            &cells,
            &bs.shown_values,
            Some(&data.values),
            &ours,
        )?;
        let x = role_rewrite(
            sheet,
            &bs.x,
            &bs.shown_x,
            data.x.as_deref(),
            count,
            axis,
            &ours,
            "x values",
        )?;
        let sizes = role_rewrite(
            sheet,
            &bs.sizes,
            &bs.shown_sizes,
            data.sizes.as_deref(),
            count,
            axis,
            &ours,
            "bubble sizes",
        )?;
        let literal_name = (bs.name_cell.is_none()
            && bs.shown_name.as_deref() != Some(data.name.as_str()))
        .then(|| data.name.clone());
        targets.push(Target {
            node: bs.node,
            plot: bs.plot,
            values_tag: bs.values_tag,
            name_cell: bs.name_cell,
            values: cells,
            x,
            sizes,
            literal_name,
        });
    }

    // New series: the next free row (or column) past the data, laid out like
    // the last series of their plot (name, values, own x values, sizes).
    if series.len() > b.bound.len() {
        // Numbered as the outline numbers them: surface plots, which it
        // doesn't list, don't count.
        let plots: Vec<NodeId> = chart::plots(doc, area)
            .into_iter()
            .filter(|&p| !matches!(doc.local(p), "surfaceChart" | "surface3DChart"))
            .collect();
        let max_lane = ours
            .iter()
            .chain(cat_cells.iter().flatten())
            .map(|&c| axis.lane(c))
            .max()
            .unwrap_or(0);
        let mut taken = max_lane;
        let mut next_index = next_series_index(doc, plot)?;
        for (k, data) in series.iter().enumerate().skip(b.bound.len()) {
            let plot = match data.plot {
                Some(i) => *plots.get(i as usize).ok_or_else(|| {
                    Error::InvalidEdit(format!(
                        "series {k} names plot {i}, which the chart doesn't have"
                    ))
                })?,
                None => b.bound.last().map(|t| t.plot).unwrap_or(plot),
            };
            let template = b
                .bound
                .iter()
                .rev()
                .find(|t| t.plot == plot)
                .ok_or_else(|| {
                    Error::InvalidEdit(format!("plot of series {k} has no series to copy"))
                })?;
            if doc.local(plot) == "stockChart" {
                return Err(Error::InvalidEdit(
                    "a stock chart keeps its series (high, low, close, and open)".into(),
                ));
            }
            let values = resize(&template.values, count, axis)?;
            let name = template.name_cell.or_else(|| {
                let first = values.first()?;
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
            // A scatter series whose x values other series share passes
            // them on; one with its own x values gets its own too.
            let shared_x = template.x.as_ref().filter(|x| {
                b.bound
                    .iter()
                    .any(|o| o.node != template.node && o.x.as_ref() == Some(*x))
            });
            // What the shared line holds once the existing series are written.
            let final_x = shared_x.and_then(|x| {
                shared_lines
                    .iter()
                    .find(|(l, _)| *l == x)
                    .map(|(_, v)| v.as_slice())
            });
            if let (Some(_), Some(new_x)) = (shared_x, &data.x)
                && new_x.as_slice() != final_x.unwrap_or(template.shown_x.as_slice())
            {
                return Err(Error::InvalidEdit(format!(
                    "series {k} would share the x values of the series before it; give it the same x values, or add it in the grid with its own"
                )));
            }
            let own_x = match (&template.x, shared_x) {
                (Some(x), None) => Some(resize(x, count, axis)?),
                _ => None,
            };
            let sizes = template
                .sizes
                .as_ref()
                .map(|z| resize(z, count, axis))
                .transpose()?;
            let mut shape: Vec<CellRef> = values.clone();
            shape.extend(name);
            shape.extend(own_x.iter().flatten());
            shape.extend(sizes.iter().flatten());
            let lowest = shape.iter().map(|&c| axis.lane(c)).min().unwrap_or(0);
            let shift = free_shift(
                sheet,
                axis,
                taken.saturating_add(1).saturating_sub(lowest),
                &shape,
            )?;
            let moved = |c: CellRef| {
                axis.to_lane(c, axis.lane(c).saturating_add(shift))
                    .ok_or_else(|| Error::InvalidEdit("the chart's data runs off the sheet".into()))
            };
            let move_all =
                |cells: &[CellRef]| cells.iter().map(|&c| moved(c)).collect::<Result<Vec<_>>>();
            let name_cell = name.map(moved).transpose()?;
            let value_cells = move_all(&values)?;
            let x_cells = match (&own_x, shared_x) {
                (Some(x), _) => Some(move_all(x)?),
                (None, Some(x)) => Some(resize(x, count, axis)?),
                (None, None) => None,
            };
            let size_cells = sizes.as_deref().map(move_all).transpose()?;
            taken = shape
                .iter()
                .filter_map(|&c| moved(c).ok())
                .map(|c| axis.lane(c))
                .max()
                .unwrap_or(taken);
            if let Some(cell) = name_cell {
                sheet.set_text(cell, &data.name)?;
            }
            for (j, &cell) in value_cells.iter().enumerate() {
                sheet.set_number(cell, data.values.get(j).copied().flatten())?;
            }
            // Values the template holds itself can't take new ones.
            if data.x.is_some() && x_cells.is_none() {
                return Err(Error::InvalidEdit(format!(
                    "series {k} has x values, but the series it copies keeps none in cells"
                )));
            }
            if data.sizes.is_some() && size_cells.is_none() {
                return Err(Error::InvalidEdit(format!(
                    "series {k} has bubble sizes, but the series it copies keeps none in cells"
                )));
            }
            if let (Some(own), Some(cells)) = (&own_x, &x_cells) {
                match &data.x {
                    Some(given) => {
                        for (j, &cell) in cells.iter().enumerate() {
                            sheet.set_number(cell, given.get(j).copied().flatten())?;
                        }
                    }
                    // Left out: the template's x cells as they are, text
                    // and blanks included.
                    None => {
                        for (&from, &to) in own.iter().zip(cells) {
                            copy_value(sheet, from, to)?;
                        }
                    }
                }
            }
            if let Some(cells) = &size_cells {
                for (j, &cell) in cells.iter().enumerate() {
                    // A bubble needs a size: 1 when none is given, as Excel does.
                    let size = data
                        .sizes
                        .as_ref()
                        .map_or(Some(1.0), |s| s.get(j).copied().flatten());
                    sheet.set_number(cell, size)?;
                }
            }
            // After the plot's last series (new ones included).
            let after = doc
                .children_named(plot, Ns::C, "ser")
                .last()
                .unwrap_or(template.node);
            let node = clone_series(doc, plot, template.node, next_index)?;
            doc.insert_after(after, node);
            next_index = next_index.saturating_add(1);
            targets.push(Target {
                node,
                plot,
                values_tag: template.values_tag,
                name_cell,
                values: value_cells,
                x: x_cells,
                sizes: size_cells,
                literal_name: name_cell.is_none().then(|| data.name.clone()),
            });
        }
    }
    check_targets(doc, &b, &targets)?;
    for bs in b.bound.iter().skip(series.len()) {
        doc.detach(bs.node);
    }
    let kept = target_cells(&targets, cat_cells.as_deref());
    release_cells(sheet, &ours, &kept)?;
    write_caches(
        doc,
        sheet,
        &b,
        &targets,
        cat_cells.as_deref(),
        Some(categories),
    )
}

/// A one-row or one-column range of the data sheet (`B2:L2`).
fn line_of(a1: &str, what: &str) -> Result<Vec<CellRef>> {
    let bad = || Error::InvalidEdit(format!("{what} `{a1}` is not one row or column of cells"));
    let (start, end) = parse_cells(a1).ok_or_else(bad)?;
    check_span(start, end, what, a1)?;
    SheetRange {
        sheet_written: String::new(),
        sheet: String::new(),
        start,
        end,
    }
    .line()
    .ok_or_else(bad)
}

fn cell_of(a1: &str) -> Result<CellRef> {
    match parse_cells(a1) {
        Some((a, b)) if a == b => Ok(a),
        _ => Err(Error::InvalidEdit(format!("`{a1}` is not one cell"))),
    }
}

/// What an edit's series must keep, checked before anything is written back:
/// x values only on scatter and bubble series and sizes only on bubble
/// ones, a stock chart's series unchanged, and the cells they read together
/// within what the next edit can bind.
fn check_targets(doc: &XmlDoc, b: &Binding, targets: &[Target]) -> Result<()> {
    for t in targets {
        let kind = doc.local(t.plot);
        if t.x.is_some() && !matches!(kind, "scatterChart" | "bubbleChart") {
            return Err(Error::InvalidEdit(
                "only scatter and bubble series have x values".into(),
            ));
        }
        if t.sizes.is_some() && kind != "bubbleChart" {
            return Err(Error::InvalidEdit(
                "only bubble series have bubble sizes".into(),
            ));
        }
    }
    for bs in b
        .bound
        .iter()
        .filter(|bs| doc.local(bs.plot) == "stockChart")
    {
        let kept = targets.iter().any(|t| t.node == bs.node);
        let added = targets
            .iter()
            .any(|t| t.plot == bs.plot && !b.bound.iter().any(|o| o.node == t.node));
        if !kept || added {
            return Err(Error::InvalidEdit(
                "a stock chart keeps its series (high, low, close, and open)".into(),
            ));
        }
    }
    let total: usize = targets
        .iter()
        .map(|t| {
            t.values.len() + t.x.as_ref().map_or(0, Vec::len) + t.sizes.as_ref().map_or(0, Vec::len)
        })
        .sum();
    if total > MAX_CELL_EDITS {
        return Err(Error::InvalidEdit(format!(
            "the chart would read more than {MAX_CELL_EDITS} cells"
        )));
    }
    Ok(())
}

/// A range edit that leaves out a series' x values or bubble sizes: cells
/// the series read for them are no longer read (x values become 1, 2, 3…),
/// and a bubble series, which needs sizes, is refused. Values the chart
/// holds itself stay.
fn drop_omitted_roles(doc: &mut XmlDoc, t: &Target) -> Result<()> {
    let bound = |doc: &XmlDoc, tag: &str| {
        doc.child(t.node, Ns::C, tag)
            .filter(|&d| formula_of(doc, d).is_some())
    };
    if t.sizes.is_none() && bound(doc, "bubbleSize").is_some() {
        return Err(Error::InvalidEdit(
            "a bubble series needs the cells of its bubble sizes".into(),
        ));
    }
    if t.x.is_none()
        && let Some(x) = bound(doc, "xVal")
    {
        doc.detach(x);
    }
    Ok(())
}

/// `setChartCells`: writes cells of the chart's data sheet, moves the
/// chart's data to `ranges` when given, and reads the caches back.
pub(crate) fn set_cells(
    doc: &mut XmlDoc,
    area: NodeId,
    sheet: &mut Sheet,
    sheet_name: &str,
    cells: &[ChartCellEdit],
    ranges: Option<&ChartDataRanges>,
) -> Result<()> {
    if cells.len() > MAX_CELL_EDITS {
        return Err(Error::InvalidEdit(format!(
            "a chart edit writes at most {MAX_CELL_EDITS} cells"
        )));
    }
    let b = bind(doc, area, sheet_name)?;
    for edit in cells {
        let at = cell_of(&edit.cell)?;
        match &edit.value {
            ChartCellValue::Empty => sheet.set_number(at, None)?,
            ChartCellValue::Number { value } if value.is_finite() => {
                sheet.set_number(at, Some(*value))?
            }
            ChartCellValue::Number { .. } => {
                return Err(Error::InvalidEdit(format!(
                    "{} is not a finite number",
                    edit.cell
                )));
            }
            ChartCellValue::Text { text } => sheet.set_text(at, &chart::clean_text(text))?,
            ChartCellValue::Formula { formula, result } => {
                let result = match result {
                    ChartCellResult::Empty => CellValue::Empty,
                    ChartCellResult::Number { value } if value.is_finite() => {
                        CellValue::Number(*value)
                    }
                    ChartCellResult::Number { .. } => CellValue::Error("#NUM!".into()),
                    ChartCellResult::Text { text } => CellValue::Text(chart::clean_text(text)),
                    ChartCellResult::Bool { value } => CellValue::Bool(*value),
                    ChartCellResult::Error { code } => CellValue::Error(chart::clean_text(code)),
                };
                sheet.set_formula(at, &chart::clean_text(formula), &result)?;
            }
        }
    }

    let before = b.cells();
    let (cat_cells, targets) = match ranges {
        None => {
            let targets = b
                .bound
                .iter()
                .map(|bs| Target {
                    node: bs.node,
                    plot: bs.plot,
                    values_tag: bs.values_tag,
                    name_cell: bs.name_cell,
                    values: bs.values.clone(),
                    x: bs.x.clone(),
                    sizes: bs.sizes.clone(),
                    literal_name: None,
                })
                .collect();
            (b.cats.as_ref().map(|c| c.cells.clone()), targets)
        }
        Some(r) => {
            let cat_cells = match (&r.categories, &b.cats, &b.cat_range) {
                (None, _, _) => None,
                (Some(a1), Some(c), Some(range)) if c.multi_level => {
                    if parse_cells(a1) != Some((range.start, range.end)) {
                        return Err(Error::InvalidEdit(
                            "charts with multi-level categories keep their category range".into(),
                        ));
                    }
                    Some(c.cells.clone())
                }
                (Some(a1), _, _) => Some(line_of(a1, "the categories")?),
            };
            if r.series.is_empty() {
                return Err(Error::InvalidEdit(
                    "a chart needs at least one series".into(),
                ));
            }
            if r.series.len() > MAX_SERIES {
                return Err(Error::InvalidEdit(format!(
                    "charts are limited to {MAX_SERIES} series"
                )));
            }
            let template = b
                .bound
                .last()
                .ok_or_else(|| Error::InvalidEdit("the chart has no series".into()))?;
            let mut next_index = next_series_index(doc, template.plot)?;
            // New series follow the last one, in its plot.
            let mut anchor = template.node;
            let mut targets = Vec::new();
            // Ranges that name their series keep it, wherever they stand.
            let by_series = r.series.iter().any(|sr| sr.series.is_some());
            let mut kept = vec![false; b.bound.len()];
            for (i, sr) in r.series.iter().enumerate() {
                let values = line_of(&sr.values, "a series' values")?;
                let name_cell = sr.name.as_deref().map(cell_of).transpose()?;
                let x =
                    sr.x.as_deref()
                        .map(|a1| line_of(a1, "a series' x values"))
                        .transpose()?;
                let sizes = sr
                    .sizes
                    .as_deref()
                    .map(|a1| line_of(a1, "a series' bubble sizes"))
                    .transpose()?;
                let index = if by_series {
                    sr.series.map(|n| n as usize)
                } else {
                    (i < b.bound.len()).then_some(i)
                };
                if let Some(n) = index {
                    match kept.get_mut(n) {
                        Some(seen) if !*seen => *seen = true,
                        Some(_) => {
                            return Err(Error::InvalidEdit(format!(
                                "two ranges are for series {n}"
                            )));
                        }
                        None => {
                            return Err(Error::InvalidEdit(format!("the chart has no series {n}")));
                        }
                    }
                }
                let (node, plot, values_tag) = match index.and_then(|n| b.bound.get(n)) {
                    Some(bs) => (bs.node, bs.plot, bs.values_tag),
                    None => {
                        let node = clone_series(doc, template.plot, template.node, next_index)?;
                        doc.insert_after(anchor, node);
                        anchor = node;
                        next_index = next_index.saturating_add(1);
                        (node, template.plot, template.values_tag)
                    }
                };
                targets.push(Target {
                    node,
                    plot,
                    values_tag,
                    name_cell,
                    values,
                    x,
                    sizes,
                    literal_name: None,
                });
            }
            check_targets(doc, &b, &targets)?;
            for (bs, _) in b.bound.iter().zip(&kept).filter(|(_, kept)| !**kept) {
                doc.detach(bs.node);
            }
            for t in &targets {
                drop_omitted_roles(doc, t)?;
            }
            (cat_cells, targets)
        }
    };
    let count = cat_cells
        .as_ref()
        .map(Vec::len)
        .or_else(|| targets.first().map(|t| t.values.len()))
        .unwrap_or(0);
    if count == 0 || count > MAX_CATEGORIES {
        return Err(Error::InvalidEdit(format!(
            "a chart needs 1 to {MAX_CATEGORIES} categories"
        )));
    }
    if let Some(t) = targets.iter().find(|t| t.values.len() != count) {
        return Err(Error::InvalidEdit(format!(
            "every series needs {count} values, one per category; one has {}",
            t.values.len()
        )));
    }
    let lengths = |t: &Target| {
        [t.x.as_ref(), t.sizes.as_ref()]
            .into_iter()
            .flatten()
            .map(Vec::len)
            .collect::<Vec<_>>()
    };
    if let Some(len) = targets.iter().flat_map(lengths).find(|&len| len != count) {
        return Err(Error::InvalidEdit(format!(
            "a series' x values and bubble sizes need {count} cells, as many as its values; one has {len}"
        )));
    }
    if ranges.is_some() {
        let after = target_cells(&targets, cat_cells.as_deref());
        if let (Some(old), Some(new)) = (block(&before), block(&after)) {
            sheet.fit_tables(old, new)?;
        }
    }
    write_caches(doc, sheet, &b, &targets, cat_cells.as_deref(), None)
}

/// Gives every series of a bubble chart that has no sizes cells of its own
/// holding 1 (as Excel does on a change to bubbles), each in the next free
/// row (or column) past the data, laid out like its values. Returns whether
/// any cell was written.
pub(crate) fn add_sizes(
    doc: &mut XmlDoc,
    area: NodeId,
    sheet: &mut Sheet,
    sheet_name: &str,
) -> Result<bool> {
    let b = bind(doc, area, sheet_name)?;
    let axis = b.axis;
    let mut taken = b
        .cells()
        .iter()
        .chain(b.cats.iter().flat_map(|c| c.cells.iter()))
        .map(|&c| axis.lane(c))
        .max()
        .unwrap_or(0);
    let mut wrote = false;
    for bs in b.bound.iter().filter(|s| s.sizes.is_none()) {
        let lowest = bs.values.iter().map(|&c| axis.lane(c)).min().unwrap_or(0);
        let from = taken.saturating_add(1).saturating_sub(lowest);
        let shift = free_shift(sheet, axis, from, &bs.values)?;
        let cells = bs
            .values
            .iter()
            .map(|&c| {
                axis.to_lane(c, axis.lane(c).saturating_add(shift))
                    .ok_or_else(|| Error::InvalidEdit("the chart's data runs off the sheet".into()))
            })
            .collect::<Result<Vec<_>>>()?;
        for &cell in &cells {
            sheet.set_number(cell, Some(1.0))?;
        }
        taken = cells.iter().map(|&c| axis.lane(c)).max().unwrap_or(taken);
        write_numbers(doc, sheet, &b, bs.node, "bubbleSize", &cells)?;
        wrote = true;
    }
    Ok(wrote)
}

/// Gives every series of a bubble chart whose data isn't in cells, and
/// that has no sizes, a literal size of 1 per point.
pub(crate) fn add_literal_sizes(doc: &mut XmlDoc, area: NodeId) -> Result<()> {
    for ser in chart::all_series(doc, area) {
        if doc.child(ser, Ns::C, "bubbleSize").is_some() {
            continue;
        }
        let count = doc
            .child(ser, Ns::C, "yVal")
            .map(|v| shown_numbers(doc, v).len())
            .unwrap_or(0);
        let points: String = (0..count).map(|i| point(i, "1", None)).collect();
        let sizes = import_chart_fragment(
            doc,
            &format!(
                "<c:bubbleSize><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val=\"{count}\"/>{points}</c:numLit></c:bubbleSize>"
            ),
        )?;
        doc.insert_in_order(ser, sizes, SER_ORDER);
    }
    Ok(())
}
