//! Chart outlines and chart edits: data, type, format, and new charts.

use super::*;
use crate::collab::{CollabChange, Entries, container};
use crate::inspect::{ChartOutline, ShapeKindName, ShapeOutline};
use crate::opc::{Package, Relationships};
use crate::test_support::{deck, fonts};

const COLUMN_SLIDE: usize = 0;

fn corpus(name: &str) -> Presentation {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus/generated")
        .join(name);
    Presentation::open(std::fs::read(path).unwrap()).unwrap()
}

fn collect<'a>(shapes: &'a [ShapeOutline], out: &mut Vec<&'a ShapeOutline>) {
    for s in shapes {
        if s.chart.is_some() {
            out.push(s);
        }
        collect(&s.children, out);
    }
}

/// The charts of slide `index` as `(shape id, outline)`, in z-order.
fn charts(pres: &mut Presentation, index: usize) -> Vec<(u32, ChartOutline)> {
    let slide = pres.slide_outline(index).unwrap();
    let mut found = Vec::new();
    collect(&slide.shapes, &mut found);
    found
        .into_iter()
        .map(|s| {
            assert_eq!(s.kind, ShapeKindName::Chart);
            (s.id, s.chart.clone().unwrap())
        })
        .collect()
}

fn chart(pres: &mut Presentation, index: usize, shape: u32) -> ChartOutline {
    charts(pres, index)
        .into_iter()
        .find(|(id, _)| *id == shape)
        .map(|(_, c)| c)
        .unwrap()
}

fn slide_id(pres: &Presentation, index: usize) -> u32 {
    pres.slides()[index].id
}

fn apply(pres: &mut Presentation, ops: Vec<EditOp>) -> EditResult {
    pres.apply(&ops, fonts()).unwrap()
}

/// Saves, reopens, and checks package integrity; returns the reopened deck.
fn assert_integrity(pres: &mut Presentation) -> Presentation {
    let bytes = pres.save().unwrap();
    let mut reopened = Presentation::open(bytes).unwrap();
    let problems = reopened.integrity_problems().unwrap();
    assert!(problems.is_empty(), "{problems:#?}");
    reopened
}

/// The chart part of a frame.
fn chart_part_of(pres: &mut Presentation, index: usize, shape: u32) -> String {
    let part = pres.slides()[index].part.clone();
    chart::chart_part(pres, &part, shape).unwrap()
}

fn text_of(pres: &Presentation, part: &str) -> String {
    String::from_utf8(pres.pkg.read(part).unwrap().into_owned()).unwrap()
}

/// The embedded workbook part of a chart part.
fn workbook_of(pres: &mut Presentation, chart: &str) -> String {
    let rels = pres.part_rels(chart).unwrap();
    rels.iter()
        .find(|r| r.rel_type == chart::PACKAGE_REL)
        .map(|r| rels.resolve(r))
        .unwrap()
}

fn workbook_text(pres: &Presentation, book: &str, part: &str) -> String {
    let inner = Package::open(pres.pkg.read(book).unwrap().into_owned()).unwrap();
    String::from_utf8(inner.read(part).unwrap().into_owned()).unwrap()
}

/// Pixels inside a frame (points) that are not white.
fn inked(pres: &mut Presentation, index: usize, frame: &ShapeOutline) -> usize {
    let raster = pres.render_slide(index, 960, fonts()).unwrap();
    let scale = raster.width as f32 / crate::units::emu_to_pt(pres.slide_size().0 as f64);
    let (x0, y0) = ((frame.x * scale) as u32, (frame.y * scale) as u32);
    let (x1, y1) = (
        (((frame.x + frame.w) * scale) as u32).min(raster.width),
        (((frame.y + frame.h) * scale) as u32).min(raster.height),
    );
    let mut count = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * raster.width + x) * 4) as usize;
            if raster.pixels[i..i + 3].iter().any(|&v| v < 200) {
                count += 1;
            }
        }
    }
    count
}

fn frame_of(pres: &mut Presentation, index: usize, shape: u32) -> ShapeOutline {
    let slide = pres.slide_outline(index).unwrap();
    slide.shapes.into_iter().find(|s| s.id == shape).unwrap()
}

/// Local names of the element children at `path` (chart namespace) of a chart part.
fn child_names(pres: &mut Presentation, part: &str, path: &[&str]) -> Vec<String> {
    let doc = pres.xml(part).unwrap();
    let node = doc.path(doc.root(), crate::xml::Ns::C, path).unwrap();
    doc.children(node)
        .map(|c| doc.local(c).to_owned())
        .collect()
}

fn names(c: &ChartOutline) -> Vec<&str> {
    c.series.iter().map(|s| s.name.as_str()).collect()
}

fn data(name: &str, values: &[Option<f64>]) -> ChartSeriesData {
    ChartSeriesData {
        name: name.into(),
        values: values.to_vec(),
        ..Default::default()
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

// ---- outlines ----------------------------------------------------------------

#[test]
fn corpus_chart_outlines_match_the_caches() {
    let mut pres = corpus("charts-basic.pptx");
    let slide = charts(&mut pres, 0);
    assert_eq!(slide.len(), 2);
    let revenue = &slide[0].1;
    assert_eq!(revenue.kind.name(), "column");
    assert_eq!(
        revenue.grouping.as_ref().map(|n| n.name()),
        Some("clustered")
    );
    assert_eq!(revenue.title.as_deref(), Some("Revenue ($M)"));
    assert_eq!(revenue.legend.as_ref().map(|n| n.name()), Some("bottom"));
    assert!(revenue.data_labels);
    assert!(revenue.editable);
    assert_eq!(revenue.categories, ["Q1", "Q2", "Q3", "Q4"]);
    assert_eq!(names(revenue), ["FY2023", "FY2024"]);
    assert_eq!(
        revenue.series[1].values,
        [Some(27.4), Some(29.9), Some(31.2), Some(35.6)]
    );
    let mix = &slide[1].1;
    assert_eq!(
        (mix.kind.name(), mix.grouping.as_ref().map(|n| n.name())),
        ("column", Some("stacked"))
    );
    assert_eq!(names(mix), ["Product", "Services", "Other"]);
    assert!(!mix.data_labels);

    let slide = charts(&mut pres, 1);
    let units = &slide[0].1;
    assert_eq!(units.kind.name(), "bar");
    assert_eq!(units.legend, None);
    assert_eq!(
        units.categories,
        ["North", "South", "East", "West", "Central"]
    );
    assert_eq!(units.series[0].values[2], Some(515.0));
    let line = &slide[1].1;
    assert_eq!(
        (line.kind.name(), line.grouping.as_ref().map(|n| n.name())),
        ("line", Some("standard"))
    );
    assert_eq!(line.categories.len(), 6);

    let slide = charts(&mut pres, 2);
    let kinds: Vec<(&str, Option<&str>)> = slide
        .iter()
        .map(|(_, c)| (c.kind.name(), c.grouping.as_ref().map(|n| n.name())))
        .collect();
    assert_eq!(
        kinds,
        [("pie", None), ("doughnut", None), ("area", Some("stacked"))]
    );
    assert_eq!(
        slide[0].1.series[0].values,
        [Some(0.42), Some(0.23), Some(0.2), Some(0.15)]
    );
    assert!(slide.iter().all(|(_, c)| c.editable));

    // Only charts carry the field; JSON names are camelCase.
    let outline = pres.slide_outline(0).unwrap();
    let json = serde_json::to_value(&outline).unwrap();
    let shapes = json["shapes"].as_array().unwrap();
    let chart = shapes.iter().find(|s| s["kind"] == "chart").unwrap();
    assert_eq!(chart["chart"]["dataLabels"], true);
    assert_eq!(chart["chart"]["series"][0]["values"][0], 24.1);
    assert!(
        shapes
            .iter()
            .filter(|s| s["kind"] != "chart")
            .all(|s| s.get("chart").is_none())
    );
}

#[test]
fn combo_and_specialized_charts_read_their_plots() {
    let mut pres = corpus("kitchen-sink-financial.pptx");
    let combo = &charts(&mut pres, 3)[0].1;
    assert_eq!(combo.kind.name(), "column");
    assert!(combo.editable, "its data is in workbook cells");
    assert_eq!(names(combo), ["Revenue ($M)", "Operating margin"]);
    assert_eq!(combo.series[1].color.as_deref(), Some("#ED7D31"));
    assert_eq!(combo.title, None, "two series have no automatic title");
    let donut = &charts(&mut pres, 5)[0].1;
    assert_eq!(donut.kind.name(), "doughnut");
    assert!(donut.editable && !donut.data_labels);
    assert_eq!(donut.title.as_deref(), Some("Revenue by segment ($M)"));
    assert_eq!(donut.categories, ["Product", "Subscription", "Services"]);
    let bridge = &charts(&mut pres, 6)[0].1;
    assert_eq!(
        (
            bridge.kind.name(),
            bridge.grouping.as_ref().map(|n| n.name())
        ),
        ("column", Some("stacked"))
    );
    assert!(bridge.editable);
    assert_eq!(bridge.legend, None);
    assert_eq!(names(bridge), ["Base", "Up", "Down", "Total"]);
    assert_eq!(bridge.series[0].color, None, "no fill is not a color");
    assert_eq!(bridge.series[1].color.as_deref(), Some("#70AD47"));
    assert_eq!(bridge.series[3].values[6], Some(33.4));

    let mut advanced = corpus("charts-advanced.pptx");
    let mut kinds = Vec::new();
    for i in 0..advanced.slides().len() {
        for (_, c) in charts(&mut advanced, i) {
            if matches!(c.kind.name(), "scatter" | "bubble" | "radar") {
                assert!(c.editable, "{c:?}");
            }
            kinds.push(c.kind.name().to_owned());
        }
    }
    for k in ["scatter", "bubble", "radar"] {
        assert!(kinds.iter().any(|c| c == k), "{kinds:?}");
    }
}

// ---- setChartData ------------------------------------------------------------

#[test]
fn set_chart_data_rewrites_caches_and_workbook() {
    let mut pres = corpus("charts-basic.pptx");
    let original = Package::open(pres.save().unwrap()).unwrap();
    let slide = slide_id(&pres, COLUMN_SLIDE);
    let shape = charts(&mut pres, COLUMN_SLIDE)[0].0;
    let part = chart_part_of(&mut pres, COLUMN_SLIDE, shape);
    let book = workbook_of(&mut pres, &part);
    let result = apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide,
            shape,
            categories: strings(&["H1", "H2", "H3"]),
            series: vec![
                data("FY2023", &[Some(50.0), Some(55.5), None]),
                data("FY2024", &[Some(60.0), Some(61.0), Some(62.0)]),
                data("FY2025 & beyond", &[Some(70.0), Some(-1.0), Some(0.0)]),
            ],
        }],
    );
    assert_eq!(
        result.changed_slides,
        [slide],
        "chart edits re-render their slide"
    );

    let c = chart(&mut pres, COLUMN_SLIDE, shape);
    assert_eq!(c.categories, ["H1", "H2", "H3"]);
    assert_eq!(names(&c), ["FY2023", "FY2024", "FY2025 & beyond"]);
    assert_eq!(c.series[0].values, [Some(50.0), Some(55.5), None]);
    assert_eq!(c.series[2].values, [Some(70.0), Some(-1.0), Some(0.0)]);
    assert!(
        c.series[2].color.is_some(),
        "a new series gets an accent color"
    );
    assert_ne!(c.series[2].color, c.series[0].color);
    assert!(c.data_labels && c.editable);

    let xml = text_of(&pres, &part);
    for expected in [
        "<c:f>Sheet1!$D$1</c:f>",
        "<c:f>Sheet1!$A$2:$A$4</c:f>",
        "<c:f>Sheet1!$D$2:$D$4</c:f>",
        "<c:formatCode>0.0</c:formatCode>",
        "<c:ptCount val=\"3\"/>",
        "<c:idx val=\"2\"/>",
        "<a:schemeClr val=\"accent3\"/>",
    ] {
        assert!(xml.contains(expected), "{expected} in {xml}");
    }
    assert!(!xml.contains("Q4"), "{xml}");

    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    // The fourth category's row is emptied; its cells keep their styles.
    assert!(sheet.contains("<dimension ref=\"A1:D5\"/>"), "{sheet}");
    assert!(
        sheet.contains("<row r=\"5\" spans=\"1:3\"><c r=\"A5\" s=\"1\"/><c r=\"B5\" s=\"2\"/><c r=\"C5\" s=\"2\"/></row>"),
        "{sheet}"
    );
    assert!(sheet.contains("<t>FY2025 &amp; beyond</t>"), "{sheet}");
    assert!(sheet.contains("<t>H3</t>"), "{sheet}");
    assert!(
        sheet.contains("<c r=\"B3\" s=\"2\"><v>55.5</v></c>"),
        "styles stay: {sheet}"
    );
    assert!(
        sheet.contains("<c r=\"B4\" s=\"2\"/>"),
        "blanks keep only their style: {sheet}"
    );
    // Every other workbook part keeps its bytes.
    let before = Package::open(original.read(&book).unwrap().into_owned()).unwrap();
    let after = Package::open(pres.pkg.read(&book).unwrap().into_owned()).unwrap();
    for name in before.part_names() {
        if name != "/xl/worksheets/sheet1.xml" {
            assert_eq!(
                before.read(name).unwrap(),
                after.read(name).unwrap(),
                "{name}"
            );
        }
    }

    let frame = frame_of(&mut pres, COLUMN_SLIDE, shape);
    assert!(inked(&mut pres, COLUMN_SLIDE, &frame) > 500);
    let mut reopened = assert_integrity(&mut pres);
    assert_eq!(chart(&mut reopened, COLUMN_SLIDE, shape), c);
    // Only the chart and its workbook changed.
    let saved = Package::open(pres.save().unwrap()).unwrap();
    for name in original.part_names() {
        let same = original.read(name).unwrap() == saved.read(name).unwrap();
        assert_eq!(same, name != part && name != book, "{name}");
    }
}

#[test]
fn set_chart_data_removes_series_and_trims_points() {
    let mut pres = corpus("charts-basic.pptx");
    let slide = slide_id(&pres, COLUMN_SLIDE);
    let shape = charts(&mut pres, COLUMN_SLIDE)[1].0;
    let part = chart_part_of(&mut pres, COLUMN_SLIDE, shape);
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide,
            shape,
            categories: strings(&["Q1", "Q2"]),
            series: vec![
                data("Product", &[Some(1.0), Some(2.0)]),
                data("Other", &[Some(3.0)]),
            ],
        }],
    );
    let c = chart(&mut pres, COLUMN_SLIDE, shape);
    assert_eq!(names(&c), ["Product", "Other"]);
    assert_eq!(
        c.series[1].values,
        [Some(3.0), None],
        "short series end in blanks"
    );
    assert_eq!(text_of(&pres, &part).matches("<c:ser>").count(), 2);
    assert_integrity(&mut pres);

    // A pie keeps per-point formatting only for points that still exist.
    let mut pres = corpus("charts-basic.pptx");
    let slide = slide_id(&pres, 2);
    let pie = charts(&mut pres, 2)[0].0;
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide,
            shape: pie,
            categories: strings(&["A", "B"]),
            series: vec![data("Mix", &[Some(0.6), Some(0.4)])],
        }],
    );
    let part = chart_part_of(&mut pres, 2, pie);
    let doc = pres.xml(&part).unwrap();
    let beyond = doc
        .descendants(doc.root())
        .into_iter()
        .filter(|&n| matches!(doc.local(n), "dPt" | "dLbl"))
        .filter_map(|n| chart::child_int(&doc, n, "idx"))
        .any(|i| i >= 2);
    assert!(!beyond);
    assert_eq!(chart(&mut pres, 2, pie).categories, ["A", "B"]);
    assert_integrity(&mut pres);
}

/// A new column chart (categories A2:A4, series in B and C) whose workbook
/// has a table `table_xml` over its sheet; returns (deck, shape, chart part, workbook part).
fn chart_with_table(table_xml: &str) -> (Presentation, u32, String, String) {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    let book = workbook_of(&mut pres, &part);
    let mut inner = Package::open(pres.pkg.read(&book).unwrap().into_owned()).unwrap();
    inner.write(
        "/xl/tables/table1.xml",
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>{table_xml}")
            .into_bytes(),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml"),
    );
    let mut rels = Relationships::empty("/xl/worksheets/sheet1.xml");
    rels.add_internal(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/table",
        "/xl/tables/table1.xml",
    );
    inner.write_rels(&rels);
    let sheet = String::from_utf8(
        inner
            .read("/xl/worksheets/sheet1.xml")
            .unwrap()
            .into_owned(),
    )
    .unwrap()
    .replace(
        "</worksheet>",
        "<tableParts count=\"1\"><tablePart r:id=\"rId1\"/></tableParts></worksheet>",
    );
    inner.write("/xl/worksheets/sheet1.xml", sheet.into_bytes(), None);
    pres.pkg.write(&book, inner.save().unwrap(), None);
    (pres, shape, part, book)
}

/// Rewrites a chart part's XML.
fn edit_chart_xml(pres: &mut Presentation, part: &str, edit: impl Fn(String) -> String) {
    let xml = edit(text_of(pres, part));
    pres.pkg.write(part, xml.into_bytes(), None);
}

/// Rewrites a workbook's Sheet1 XML.
fn edit_sheet_xml(pres: &mut Presentation, book: &str, edit: impl Fn(String) -> String) {
    let mut inner = Package::open(pres.pkg.read(book).unwrap().into_owned()).unwrap();
    let sheet = edit(
        String::from_utf8(
            inner
                .read("/xl/worksheets/sheet1.xml")
                .unwrap()
                .into_owned(),
        )
        .unwrap(),
    );
    inner.write("/xl/worksheets/sheet1.xml", sheet.into_bytes(), None);
    pres.pkg.write(book, inner.save().unwrap(), None);
}

#[test]
fn set_chart_data_keeps_a_larger_table_and_its_column_definitions() {
    // The table reaches past the data (column D, rows 5-6), and its second
    // column has a calculated formula.
    let (mut pres, shape, _, book) = chart_with_table(
        r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Table1" displayName="Table1" ref="A1:D6" totalsRowShown="0"><autoFilter ref="A1:D6"/><tableColumns count="4"><tableColumn id="1" name="Region"/><tableColumn id="2" name="2024"><calculatedColumnFormula>[@2025]*2</calculatedColumnFormula></tableColumn><tableColumn id="3" name="2025"/><tableColumn id="4" name="Notes"/></tableColumns></table>"#,
    );
    let c = chart(&mut pres, 0, shape);
    let (mut categories, mut series) = shown(&c);
    categories.push("West".into());
    for s in &mut series {
        s.values.push(Some(5.0));
    }
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories,
            series,
        }],
    );
    let table = workbook_text(&pres, &book, "/xl/tables/table1.xml");
    assert!(
        table.contains("ref=\"A1:D6\""),
        "the table keeps its extent: {table}"
    );
    assert!(
        table.contains("<calculatedColumnFormula>[@2025]*2</calculatedColumnFormula>"),
        "{table}"
    );
    assert!(table.contains("name=\"Notes\""), "{table}");
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_data_moves_only_the_table_edges_that_were_the_datas() {
    let (mut pres, shape, _, book) = chart_with_table(
        r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Table1" displayName="Table1" ref="A1:C4" totalsRowShown="0"><autoFilter ref="A1:C4"/><tableColumns count="3"><tableColumn id="1" name="Region"/><tableColumn id="2" name="2024"><calculatedColumnFormula>1+1</calculatedColumnFormula></tableColumn><tableColumn id="3" name="2025"/></tableColumns></table>"#,
    );
    let c = chart(&mut pres, 0, shape);
    let (categories, mut series) = shown(&c);
    series.push(data("2026", &[Some(1.0), Some(2.0), Some(3.0)]));
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories,
            series,
        }],
    );
    let table = workbook_text(&pres, &book, "/xl/tables/table1.xml");
    assert!(table.contains("ref=\"A1:D4\""), "{table}");
    assert!(
        table.contains("<calculatedColumnFormula>1+1</calculatedColumnFormula>"),
        "{table}"
    );
    assert!(
        table.contains("<tableColumn id=\"4\" name=\"2026\"/>"),
        "{table}"
    );
    assert!(table.contains("count=\"4\""), "{table}");
}

#[test]
fn set_chart_data_never_grows_over_formulas_or_another_series() {
    // A formula with no cached result under the categories.
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    let book = workbook_of(&mut pres, &part);
    edit_sheet_xml(&mut pres, &book, |s| {
        s.replace(
            "</sheetData>",
            "<row r=\"5\"><c r=\"B5\"><f>B2+B3</f></c></row></sheetData>",
        )
    });
    let c = chart(&mut pres, 0, shape);
    let (mut categories, mut series) = shown(&c);
    categories.push("West".into());
    for s in &mut series {
        s.values.push(Some(1.0));
    }
    let err = pres
        .apply(
            &[EditOp::SetChartData {
                slide: 256,
                shape,
                categories,
                series,
            }],
            fonts(),
        )
        .unwrap_err();
    assert!(err.to_string().contains("B5"), "{err}");

    // Two series side by side in one row: the first can't grow into the second.
    let (mut pres, shape, part, _) = rows_chart();
    edit_chart_xml(&mut pres, &part, |x| {
        x.replace("Sheet1!$B$3:$E$3", "Sheet1!$F$2:$I$2")
    });
    let c = chart(&mut pres, 0, shape);
    let (mut categories, mut series) = shown(&c);
    categories.push("2013".into());
    for s in &mut series {
        s.values.push(Some(1.0));
    }
    let err = pres
        .apply(
            &[EditOp::SetChartData {
                slide: 256,
                shape,
                categories,
                series,
            }],
            fonts(),
        )
        .unwrap_err();
    assert!(err.to_string().contains("F2"), "{err}");
}

#[test]
fn set_chart_data_rewrites_literal_and_numeric_categories() {
    // Categories the chart holds itself, values in cells.
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    edit_chart_xml(&mut pres, &part, |x| {
        let literal = "<c:cat><c:strLit><c:ptCount val=\"3\"/><c:pt idx=\"0\"><c:v>North</c:v></c:pt><c:pt idx=\"1\"><c:v>South</c:v></c:pt><c:pt idx=\"2\"><c:v>East</c:v></c:pt></c:strLit></c:cat>";
        let mut out = String::new();
        let mut rest = x.as_str();
        while let Some(start) = rest.find("<c:cat>") {
            let end = rest[start..].find("</c:cat>").unwrap() + start + "</c:cat>".len();
            out.push_str(&rest[..start]);
            out.push_str(literal);
            rest = &rest[end..];
        }
        out.push_str(rest);
        out
    });
    let c = chart(&mut pres, 0, shape);
    let (_, series) = shown(&c);
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories: strings(&["X", "Y", "Z"]),
            series,
        }],
    );
    assert_eq!(chart(&mut pres, 0, shape).categories, ["X", "Y", "Z"]);

    // Numeric categories that become text keep their labels.
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    let c = chart(&mut pres, 0, shape);
    let (_, series) = shown(&c);
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories: strings(&["1", "2", "3"]),
            series: series.clone(),
        }],
    );
    edit_chart_xml(&mut pres, &part, |x| {
        x.replace("<c:cat><c:strRef>", "<c:cat><c:numRef>")
            .replace("</c:strRef></c:cat>", "</c:numRef></c:cat>")
            .replace("<c:strCache><c:ptCount val=\"3\"/><c:pt idx=\"0\"><c:v>1</c:v>", "<c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"3\"/><c:pt idx=\"0\"><c:v>1</c:v>")
            .replace("<c:v>3</c:v></c:pt></c:strCache></c:numRef>", "<c:v>3</c:v></c:pt></c:numCache></c:numRef>")
    });
    assert!(text_of(&pres, &part).contains("<c:cat><c:numRef>"));
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories: strings(&["North", "South", "East"]),
            series,
        }],
    );
    assert_eq!(
        chart(&mut pres, 0, shape).categories,
        ["North", "South", "East"]
    );
    assert!(text_of(&pres, &part).contains("<c:cat><c:strRef>"));
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_data_refuses_a_workbook_whose_sheet_is_missing() {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    edit_chart_xml(&mut pres, &part, |x| x.replace("Sheet1!", "Missing!"));
    let before = text_of(&pres, &part);
    let c = chart(&mut pres, 0, shape);
    let (categories, series) = shown(&c);
    let err = pres
        .apply(
            &[EditOp::SetChartData {
                slide: 256,
                shape,
                categories,
                series,
            }],
            fonts(),
        )
        .unwrap_err();
    assert!(err.to_string().contains("can't be read"), "{err}");
    assert_eq!(text_of(&pres, &part), before, "nothing changed");
}

#[test]
fn set_chart_data_updates_a_workbook_table() {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    let book = workbook_of(&mut pres, &part);
    // Give the workbook a table over its data, as PowerPoint does.
    let mut inner = Package::open(pres.pkg.read(&book).unwrap().into_owned()).unwrap();
    let table = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Table1" displayName="Table1" ref="A1:C4" totalsRowShown="0"><autoFilter ref="A1:C4"/><tableColumns count="3"><tableColumn id="1" name=" "/><tableColumn id="2" name="North"/><tableColumn id="3" name="South"/></tableColumns><tableStyleInfo name="TableStyleMedium2" showFirstColumn="0" showLastColumn="0" showRowStripes="1" showColumnStripes="0"/></table>"#;
    inner.write(
        "/xl/tables/table1.xml",
        table.as_bytes().to_vec(),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml"),
    );
    let mut rels = Relationships::empty("/xl/worksheets/sheet1.xml");
    rels.add_internal(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/table",
        "/xl/tables/table1.xml",
    );
    inner.write_rels(&rels);
    let sheet = String::from_utf8(
        inner
            .read("/xl/worksheets/sheet1.xml")
            .unwrap()
            .into_owned(),
    )
    .unwrap()
    .replace(
        "</worksheet>",
        "<tableParts count=\"1\"><tablePart r:id=\"rId1\"/></tableParts></worksheet>",
    );
    inner.write("/xl/worksheets/sheet1.xml", sheet.into_bytes(), None);
    pres.pkg.write(&book, inner.save().unwrap(), None);

    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories: strings(&["a", "b", "c", "d"]),
            series: vec![
                data("East", &[Some(1.0); 4]),
                data("West", &[Some(2.0); 4]),
                data("east", &[Some(3.0); 4]),
            ],
        }],
    );
    let table = workbook_text(&pres, &book, "/xl/tables/table1.xml");
    assert!(table.contains("ref=\"A1:D5\""), "{table}");
    assert!(table.contains("<autoFilter ref=\"A1:D5\"/>"), "{table}");
    assert!(
        table.contains("<tableColumns count=\"4\"><tableColumn id=\"1\" name=\"Category\"/><tableColumn id=\"2\" name=\"East\"/><tableColumn id=\"3\" name=\"West\"/><tableColumn id=\"4\" name=\"east2\"/></tableColumns>"),
        "{table}"
    );
    assert!(table.contains("TableStyleMedium2"), "{table}");
    // Header cells match the table's column names.
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    assert!(
        sheet.contains("<c r=\"A1\" t=\"inlineStr\"><is><t>Category</t></is></c>"),
        "{sheet}"
    );
    assert!(sheet.contains("<t>east2</t>"), "{sheet}");
    assert!(sheet.contains("<tablePart r:id=\"rId1\"/>"), "{sheet}");
    assert_integrity(&mut pres);
}

// ---- setChartData over a workbook laid out in rows ------------------------------

const ACCOUNTING: &str = r#"_(* #,##0.00_);_(* \(#,##0.00\);_(* &quot;-&quot;??_);_(@_)"#;

/// A column chart over a workbook shaped like many real decks: categories
/// across row 1, one series per row (both named the same), formulas in the
/// second series, an unplotted totals row, a rich-text category, accounting
/// formats, and caches holding noisy formula results.
fn rows_chart() -> (Presentation, u32, String, String) {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    let book = workbook_of(&mut pres, &part);

    let cat = |row: u32| {
        format!(
            "<c:cat><c:strRef><c:f>Sheet1!$B$1:$E$1</c:f><c:strCache><c:ptCount val=\"4\"/><c:pt idx=\"0\"><c:v>2009</c:v></c:pt><c:pt idx=\"1\"><c:v>2010</c:v></c:pt><c:pt idx=\"2\"><c:v>2011</c:v></c:pt><c:pt idx=\"3\"><c:v>2012 (Proj)</c:v></c:pt></c:strCache></c:strRef></c:cat><!--{row}-->"
        )
    };
    let series = format!(
        "<c:ser><c:idx val=\"2\"/><c:order val=\"0\"/><c:tx><c:strRef><c:f>Sheet1!$A$2</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>Graph information</c:v></c:pt></c:strCache></c:strRef></c:tx>{}<c:val><c:numRef><c:f>Sheet1!$B$2:$E$2</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"4\"/><c:pt idx=\"1\" formatCode=\"{ACCOUNTING}\"><c:v>0.45500000000000002</c:v></c:pt><c:pt idx=\"2\" formatCode=\"{ACCOUNTING}\"><c:v>1.5249999999999975</c:v></c:pt><c:pt idx=\"3\" formatCode=\"{ACCOUNTING}\"><c:v>2.2200000000000002</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser><c:ser><c:idx val=\"0\"/><c:order val=\"1\"/><c:tx><c:strRef><c:f>Sheet1!$A$3</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>Graph information</c:v></c:pt></c:strCache></c:strRef></c:tx>{}<c:val><c:numRef><c:f>Sheet1!$B$3:$E$3</c:f><c:numCache><c:formatCode>{ACCOUNTING}</c:formatCode><c:ptCount val=\"4\"/><c:pt idx=\"0\"><c:v>-1</c:v></c:pt><c:pt idx=\"1\"><c:v>5.8330000000000002</c:v></c:pt><c:pt idx=\"2\"><c:v>5.8309999999999986</c:v></c:pt><c:pt idx=\"3\"><c:v>3.4999999999999987</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>",
        cat(2),
        cat(3)
    );
    let xml = text_of(&pres, &part);
    let start = xml.find("<c:ser>").unwrap();
    let end = xml.rfind("</c:ser>").unwrap() + "</c:ser>".len();
    let xml = format!("{}{series}{}", &xml[..start], &xml[end..]);
    pres.pkg.write(&part, xml.into_bytes(), None);

    let mut inner = Package::open(pres.pkg.read(&book).unwrap().into_owned()).unwrap();
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    inner.write(
        "/xl/worksheets/sheet1.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><worksheet xmlns=\"{main}\"><dimension ref=\"A1:E4\"/><sheetData><row r=\"1\" spans=\"1:5\"><c r=\"B1\"><v>2009</v></c><c r=\"C1\"><v>2010</v></c><c r=\"D1\"><v>2011</v></c><c r=\"E1\" t=\"s\"><v>0</v></c></row><row r=\"2\" spans=\"1:5\"><c r=\"A2\" t=\"s\"><v>1</v></c><c r=\"B2\" s=\"1\"/><c r=\"C2\" s=\"1\"><v>0.45500000000000002</v></c><c r=\"D2\" s=\"1\"><v>1.5249999999999999</v></c><c r=\"E2\" s=\"1\"><v>2.2200000000000002</v></c></row><row r=\"3\" spans=\"1:5\"><c r=\"A3\" t=\"s\"><v>1</v></c><c r=\"B3\" s=\"1\"><v>-1</v></c><c r=\"C3\" s=\"1\"><f>6.288-C2</f><v>5.8330000000000002</v></c><c r=\"D3\" s=\"1\"><f>7.356-D2</f><v>5.8309999999999995</v></c><c r=\"E3\" s=\"1\"><f>5.72-E2</f><v>3.4999999999999996</v></c></row><row r=\"4\" spans=\"1:5\"><c r=\"A4\" t=\"s\"><v>1</v></c><c r=\"B4\" s=\"1\"><f>SUM(B2:B3)</f><v>-1</v></c><c r=\"C4\" s=\"1\"><f>SUM(C2:C3)</f><v>6.288</v></c></row></sheetData></worksheet>"
        )
        .into_bytes(),
        None,
    );
    inner.write(
        "/xl/sharedStrings.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><sst xmlns=\"{main}\" count=\"4\" uniqueCount=\"2\"><si><r><t>2012 (</t></r><r><rPr><b/></rPr><t>Proj</t></r><r><t>)</t></r></si><si><t>Graph information</t></si></sst>"
        )
        .into_bytes(),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"),
    );
    inner.write(
        "/xl/styles.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><styleSheet xmlns=\"{main}\"><numFmts count=\"1\"><numFmt numFmtId=\"43\" formatCode=\"{ACCOUNTING}\"/></numFmts><fonts count=\"1\"><font><sz val=\"10\"/><name val=\"Arial\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"43\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/></cellXfs></styleSheet>"
        )
        .into_bytes(),
        None,
    );
    inner.write(
        "/xl/calcChain.xml",
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><calcChain xmlns=\"{main}\"><c r=\"C3\" i=\"1\"/><c r=\"D3\"/><c r=\"E3\"/><c r=\"B4\"/><c r=\"C4\"/></calcChain>").into_bytes(),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.calcChain+xml"),
    );
    let mut rels = inner.rels("/xl/workbook.xml").unwrap();
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    rels.add_internal(&format!("{rel}/sharedStrings"), "/xl/sharedStrings.xml");
    rels.add_internal(&format!("{rel}/calcChain"), "/xl/calcChain.xml");
    inner.write_rels(&rels);
    pres.pkg.write(&book, inner.save().unwrap(), None);
    (pres, shape, part, book)
}

/// The data the chart shows, as an editor sends it back unchanged.
fn shown(c: &ChartOutline) -> (Vec<String>, Vec<ChartSeriesData>) {
    let series = c.series.iter().map(|s| data(&s.name, &s.values)).collect();
    (c.categories.clone(), series)
}

#[test]
fn rows_workbook_outline_reads_names_formats_and_blanks() {
    let (mut pres, shape, _, _) = rows_chart();
    let c = chart(&mut pres, 0, shape);
    assert_eq!(c.categories, ["2009", "2010", "2011", "2012 (Proj)"]);
    assert_eq!(names(&c), ["Graph information", "Graph information"]);
    assert_eq!(c.series[0].values[0], None, "a blank cell is a blank");
    assert_eq!(c.series[0].format_code.as_deref(), Some("General"));
    let accounting = ACCOUNTING.replace("&quot;", "\"");
    assert_eq!(
        c.series[0].point_format_codes,
        [
            None,
            Some(accounting.clone()),
            Some(accounting.clone()),
            Some(accounting.clone())
        ]
    );
    assert_eq!(
        c.series[1].format_code.as_deref(),
        Some(accounting.as_str())
    );
    assert!(c.series[1].point_format_codes.is_empty());
    assert!(c.editable);
}

#[test]
fn set_chart_data_patches_only_changed_cells_of_a_rows_workbook() {
    let (mut pres, shape, part, book) = rows_chart();
    let before = Package::open(pres.pkg.read(&book).unwrap().into_owned()).unwrap();
    let c = chart(&mut pres, 0, shape);
    let (categories, mut series) = shown(&c);
    series[0].values[1] = Some(0.5);
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories,
            series,
        }],
    );

    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    assert!(
        sheet.contains("<c r=\"C2\" s=\"1\"><v>0.5</v></c>"),
        "{sheet}"
    );
    for kept in [
        "<c r=\"C3\" s=\"1\"><f>6.288-C2</f><v>5.8330000000000002</v></c>",
        "<c r=\"D3\" s=\"1\"><f>7.356-D2</f>",
        "<c r=\"B4\" s=\"1\"><f>SUM(B2:B3)</f>",
        "<c r=\"E1\" t=\"s\"><v>0</v></c>",
        "<c r=\"A2\" t=\"s\"><v>1</v></c>",
        "<c r=\"A3\" t=\"s\"><v>1</v></c>",
        "<c r=\"B2\" s=\"1\"/>",
        "<c r=\"D2\" s=\"1\"><v>1.5249999999999999</v></c>",
    ] {
        assert!(sheet.contains(kept), "{kept} in {sheet}");
    }
    let after = Package::open(pres.pkg.read(&book).unwrap().into_owned()).unwrap();
    for name in [
        "/xl/sharedStrings.xml",
        "/xl/styles.xml",
        "/xl/calcChain.xml",
    ] {
        assert_eq!(
            before.read(name).unwrap(),
            after.read(name).unwrap(),
            "{name}"
        );
    }
    let workbook = workbook_text(&pres, &book, "/xl/workbook.xml");
    assert!(workbook.contains("fullCalcOnLoad=\"1\""), "{workbook}");

    // The caches are read back from the cells: formulas' results as the
    // workbook holds them, formats as the cells carry them.
    let xml = text_of(&pres, &part);
    for expected in [
        "<c:f>Sheet1!$A$2</c:f>",
        "<c:f>Sheet1!$B$1:$E$1</c:f>",
        "<c:f>Sheet1!$B$2:$E$2</c:f>",
        "<c:f>Sheet1!$B$3:$E$3</c:f>",
        "<c:pt idx=\"3\"><c:v>2012 (Proj)</c:v></c:pt>",
        "<c:pt idx=\"0\"><c:v>2009</c:v></c:pt>",
        "<c:pt idx=\"1\" formatCode=",
    ] {
        assert!(xml.contains(expected), "{expected} in {xml}");
    }
    let c = chart(&mut pres, 0, shape);
    assert_eq!(
        c.series[0].values,
        [None, Some(0.5), Some(1.525), Some(2.22)]
    );
    assert_eq!(
        c.series[1].values[2],
        Some(5.8309999999999995),
        "the workbook's result, not the cache's"
    );
    assert_eq!(names(&c), ["Graph information", "Graph information"]);
    let accounting = ACCOUNTING.replace("&quot;", "\"");
    assert_eq!(c.series[0].point_format_codes[1], Some(accounting.clone()));
    assert_eq!(
        c.series[1].format_code.as_deref(),
        Some(accounting.as_str())
    );
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_data_replacing_a_formula_drops_the_calculation_chain() {
    let (mut pres, shape, _, book) = rows_chart();
    let c = chart(&mut pres, 0, shape);
    let (categories, mut series) = shown(&c);
    series[1].values[2] = Some(9.0);
    series[1].name = "Forecast".into();
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories,
            series,
        }],
    );
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    assert!(
        sheet.contains("<c r=\"D3\" s=\"1\"><v>9</v></c>"),
        "{sheet}"
    );
    assert!(
        sheet.contains("<c r=\"C3\" s=\"1\"><f>6.288-C2</f>"),
        "{sheet}"
    );
    assert!(
        sheet.contains("<c r=\"A3\" t=\"inlineStr\"><is><t>Forecast</t></is></c>"),
        "{sheet}"
    );
    assert!(
        sheet.contains("<c r=\"A2\" t=\"s\"><v>1</v></c>"),
        "{sheet}"
    );
    let inner = Package::open(pres.pkg.read(&book).unwrap().into_owned()).unwrap();
    assert!(!inner.has_part("/xl/calcChain.xml"));
    assert_eq!(
        names(&chart(&mut pres, 0, shape)),
        ["Graph information", "Forecast"]
    );
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_data_grows_and_shrinks_a_rows_workbook_in_place() {
    let (mut pres, shape, part, book) = rows_chart();
    let c = chart(&mut pres, 0, shape);
    let (mut categories, mut series) = shown(&c);
    // One more category: column F, past every series.
    categories.push("2013".into());
    series[0].values.push(Some(3.0));
    series[1].values.push(None);
    // One more series: row 4 holds the totals, so it goes to row 5.
    series.push(data(
        "Target",
        &[Some(1.0), Some(2.0), None, Some(4.0), Some(5.0)],
    ));
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories,
            series,
        }],
    );
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    for expected in [
        "<c r=\"F1\"><v>2013</v></c>",
        "<c r=\"F2\"><v>3</v></c>",
        "<c r=\"A5\" t=\"inlineStr\"><is><t>Target</t></is></c>",
        "<c r=\"B5\"><v>1</v></c>",
        "<c r=\"F5\"><v>5</v></c>",
        "<c r=\"B4\" s=\"1\"><f>SUM(B2:B3)</f>",
        "<dimension ref=\"A1:F5\"/>",
    ] {
        assert!(sheet.contains(expected), "{expected} in {sheet}");
    }
    assert!(!sheet.contains("r=\"D5\""), "blanks write no cell: {sheet}");
    let xml = text_of(&pres, &part);
    for expected in [
        "<c:f>Sheet1!$B$1:$F$1</c:f>",
        "<c:f>Sheet1!$B$3:$F$3</c:f>",
        "<c:f>Sheet1!$A$5</c:f>",
        "<c:f>Sheet1!$B$5:$F$5</c:f>",
    ] {
        assert!(xml.contains(expected), "{expected} in {xml}");
    }
    let c = chart(&mut pres, 0, shape);
    assert_eq!(c.categories.len(), 5);
    assert_eq!(
        names(&c),
        ["Graph information", "Graph information", "Target"]
    );
    assert_integrity(&mut pres);

    // Dropping a series and a category shrinks the ranges and empties the
    // cells they held; the totals row stays.
    let (mut categories, mut series) = shown(&c);
    categories.truncate(3);
    series.truncate(1);
    series[0].values.truncate(3);
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories,
            series,
        }],
    );
    let xml = text_of(&pres, &part);
    assert!(xml.contains("<c:f>Sheet1!$B$2:$D$2</c:f>"), "{xml}");
    assert_eq!(xml.matches("<c:ser>").count(), 1);
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    assert!(
        !sheet.contains("Target") && !sheet.contains("<v>5</v>"),
        "{sheet}"
    );
    assert!(sheet.contains("<c r=\"E2\" s=\"1\"/>"), "{sheet}");
    assert!(
        sheet.contains("<c r=\"C4\" s=\"1\"><f>SUM(C2:C3)</f>"),
        "{sheet}"
    );
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_data_refuses_to_grow_over_other_cells() {
    // A new chart keeps series in columns: categories in A2:A4, values in
    // B and C. A note under the data blocks a fourth category.
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    let book = workbook_of(&mut pres, &part);
    let mut inner = Package::open(pres.pkg.read(&book).unwrap().into_owned()).unwrap();
    let sheet = String::from_utf8(inner.read("/xl/worksheets/sheet1.xml").unwrap().into_owned())
        .unwrap()
        .replace(
            "</sheetData>",
            "<row r=\"5\"><c r=\"A5\" t=\"inlineStr\"><is><t>Source: survey</t></is></c></row></sheetData>",
        );
    inner.write("/xl/worksheets/sheet1.xml", sheet.into_bytes(), None);
    pres.pkg.write(&book, inner.save().unwrap(), None);

    let c = chart(&mut pres, 0, shape);
    let (mut categories, mut series) = shown(&c);
    categories.push("West".into());
    for s in &mut series {
        s.values.push(Some(1.0));
    }
    let err = pres
        .apply(
            &[EditOp::SetChartData {
                slide: 256,
                shape,
                categories: categories.clone(),
                series: series.clone(),
            }],
            fonts(),
        )
        .unwrap_err();
    assert!(err.to_string().contains("A5"), "{err}");

    // A new series takes the next free column.
    let (categories, mut series) = shown(&c);
    series.push(data("2026", &[Some(1.0), Some(2.0), Some(3.0)]));
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories,
            series,
        }],
    );
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    assert!(
        sheet.contains("<c r=\"D1\" t=\"inlineStr\"><is><t>2026</t></is></c>"),
        "{sheet}"
    );
    assert!(sheet.contains("<c r=\"D4\"><v>3</v></c>"), "{sheet}");
    assert!(sheet.contains("Source: survey"), "{sheet}");
    assert!(text_of(&pres, &part).contains("<c:f>Sheet1!$D$2:$D$4</c:f>"));
    assert_integrity(&mut pres);
}

// ---- setChartCells -----------------------------------------------------------

fn cell(at: &str, value: ChartCellValue) -> ChartCellEdit {
    ChartCellEdit {
        cell: at.into(),
        value,
    }
}

fn range(name: Option<&str>, values: &str) -> ChartSeriesRange {
    ChartSeriesRange {
        name: name.map(str::to_owned),
        values: values.into(),
        x: None,
        sizes: None,
        series: None,
    }
}

#[test]
fn outlines_say_where_a_charts_data_lives() {
    let (mut pres, shape, _, book) = rows_chart();
    let c = chart(&mut pres, 0, shape);
    let data = c.data.unwrap();
    assert_eq!(data.workbook, book);
    assert_eq!(data.sheet, "Sheet1");
    assert_eq!(
        data.ranges,
        ChartDataRanges {
            categories: Some("B1:E1".into()),
            series: vec![range(Some("A2"), "B2:E2"), range(Some("A3"), "B3:E3")],
        }
    );
    assert_eq!(
        pres.embedded_bytes(&data.workbook).unwrap(),
        pres.pkg.read(&book).unwrap().into_owned()
    );
    assert!(pres.embedded_bytes("/ppt/slides/slide1.xml").is_err());
}

#[test]
fn set_chart_cells_writes_values_and_formula_results() {
    let (mut pres, shape, _, book) = rows_chart();
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![
                cell("C2", ChartCellValue::Number { value: 0.5 }),
                cell(
                    "C3",
                    ChartCellValue::Formula {
                        formula: "6.288-C2".into(),
                        result: ChartCellResult::Number { value: 5.788 },
                    },
                ),
                cell(
                    "C4",
                    ChartCellValue::Formula {
                        formula: "=SUM(C2:C3)".into(),
                        result: ChartCellResult::Number { value: 6.288 },
                    },
                ),
                cell(
                    "A3",
                    ChartCellValue::Text {
                        text: "Rest".into(),
                    },
                ),
            ],
            ranges: None,
        }],
    );
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    for expected in [
        "<c r=\"C2\" s=\"1\"><v>0.5</v></c>",
        "<c r=\"C3\" s=\"1\"><f>6.288-C2</f><v>5.788</v></c>",
        "<c r=\"C4\" s=\"1\"><f>SUM(C2:C3)</f><v>6.288</v></c>",
        "<c r=\"A3\" t=\"inlineStr\"><is><t>Rest</t></is></c>",
        "<c r=\"D3\" s=\"1\"><f>7.356-D2</f>",
    ] {
        assert!(sheet.contains(expected), "{expected} in {sheet}");
    }
    let c = chart(&mut pres, 0, shape);
    assert_eq!(names(&c), ["Graph information", "Rest"]);
    assert_eq!(c.series[0].values[1], Some(0.5));
    assert_eq!(c.series[1].values[1], Some(5.788));
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_cells_moves_the_data_to_new_ranges() {
    let (mut pres, shape, part, book) = rows_chart();
    // A third series in row 5 and a fifth category in column F.
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![
                cell("F1", ChartCellValue::Number { value: 2013.0 }),
                cell(
                    "A5",
                    ChartCellValue::Text {
                        text: "Target".into(),
                    },
                ),
                cell("B5", ChartCellValue::Number { value: 1.0 }),
                cell("F5", ChartCellValue::Number { value: 5.0 }),
            ],
            ranges: Some(ChartDataRanges {
                categories: Some("B1:F1".into()),
                series: vec![
                    range(Some("A2"), "B2:F2"),
                    range(Some("A3"), "B3:F3"),
                    range(Some("A5"), "B5:F5"),
                ],
            }),
        }],
    );
    let c = chart(&mut pres, 0, shape);
    assert_eq!(
        c.categories,
        ["2009", "2010", "2011", "2012 (Proj)", "2013"]
    );
    assert_eq!(
        names(&c),
        ["Graph information", "Graph information", "Target"]
    );
    assert_eq!(c.series[2].values, [Some(1.0), None, None, None, Some(5.0)]);
    assert!(text_of(&pres, &part).contains("<c:f>Sheet1!$B$5:$F$5</c:f>"));
    assert!(c.series[2].color.is_some(), "a new series gets a color");

    // Dropping series keeps their cells: the grid empties what it removes.
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![],
            ranges: Some(ChartDataRanges {
                categories: Some("B1:C1".into()),
                series: vec![range(None, "B3:C3")],
            }),
        }],
    );
    let c = chart(&mut pres, 0, shape);
    assert_eq!(c.categories, ["2009", "2010"]);
    assert_eq!(c.series.len(), 1);
    assert_eq!(c.series[0].values, [Some(-1.0), Some(5.833)]);
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    assert!(sheet.contains("Target"), "{sheet}");
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_cells_refuses_mismatched_ranges() {
    let (mut pres, shape, _, _) = rows_chart();
    for (ranges, expected) in [
        (
            ChartDataRanges {
                categories: Some("B1:E1".into()),
                series: vec![range(None, "B2:D2")],
            },
            "every series needs 4 values",
        ),
        (
            ChartDataRanges {
                categories: Some("B1:C2".into()),
                series: vec![range(None, "B2:C2")],
            },
            "not one row or column",
        ),
        (
            ChartDataRanges {
                categories: None,
                series: vec![],
            },
            "at least one series",
        ),
        (
            ChartDataRanges {
                categories: Some("B1:E1".into()),
                series: vec![range(Some("A2:A3"), "B2:E2")],
            },
            "not one cell",
        ),
    ] {
        let err = pres
            .apply(
                &[EditOp::SetChartCells {
                    slide: 256,
                    shape,
                    cells: vec![],
                    ranges: Some(ranges),
                }],
                fonts(),
            )
            .unwrap_err();
        assert!(err.to_string().contains(expected), "{expected}: {err}");
    }
    let err = pres
        .apply(
            &[EditOp::SetChartCells {
                slide: 256,
                shape,
                cells: vec![cell("B2:B3", ChartCellValue::Empty)],
                ranges: None,
            }],
            fonts(),
        )
        .unwrap_err();
    assert!(err.to_string().contains("not one cell"), "{err}");
}

#[test]
fn chart_cell_ops_read_their_json() {
    let op: EditOp = serde_json::from_str(
        r#"{"op":"setChartCells","slide":256,"shape":4,"cells":[{"cell":"B2","value":{"type":"number","value":1.5}},{"cell":"C2","value":{"type":"formula","formula":"B2*2","result":{"type":"number","value":3}}},{"cell":"D2","value":{"type":"empty"}}],"ranges":{"categories":"B1:D1","series":[{"name":"A2","values":"B2:D2"}]}}"#,
    )
    .unwrap();
    assert!(matches!(
        op,
        EditOp::SetChartCells { ref cells, ranges: Some(_), .. } if cells.len() == 3
    ));
}

// ---- every chart type through its cells -------------------------------------

/// The first chart of a deck whose outline passes `pick`: (slide index,
/// slide id, shape id, outline).
fn find_chart(
    pres: &mut Presentation,
    pick: impl Fn(&ChartOutline) -> bool,
) -> (usize, u32, u32, ChartOutline) {
    for i in 0..pres.slides().len() {
        for (shape, c) in charts(pres, i) {
            if pick(&c) {
                return (i, slide_id(pres, i), shape, c);
            }
        }
    }
    panic!("no such chart");
}

/// The first cell of an A1 range (`B2:B6` → `B2`).
fn first_cell(range: &str) -> String {
    range.split(':').next().unwrap_or(range).to_owned()
}

#[test]
fn outlines_bind_every_chart_type_with_workbook_cells() {
    let mut pres = corpus("charts-advanced.pptx");
    // A combination: columns and a line, each its own plot.
    let (_, _, _, combo) = find_chart(&mut pres, |c| c.plots.len() == 2);
    assert_eq!(
        combo
            .plots
            .iter()
            .map(|p| p.kind.as_str())
            .collect::<Vec<_>>(),
        ["column", "line"]
    );
    assert_eq!(
        combo.series.iter().map(|s| s.plot).collect::<Vec<_>>(),
        [0, 1]
    );
    let ranges = combo.data.as_ref().unwrap().ranges.clone();
    assert_eq!(ranges.series.len(), 2);
    assert!(ranges.categories.is_some());

    // Scatter: x values per series, and no categories.
    let (_, _, _, scatter) = find_chart(&mut pres, |c| c.kind.name() == "scatter");
    let data = scatter.data.as_ref().unwrap();
    assert!(data.ranges.categories.is_none(), "{data:?}");
    assert!(data.ranges.series.iter().all(|s| s.x.is_some()), "{data:?}");
    assert!(scatter.series.iter().all(|s| s.x.is_some()));

    // Bubble: x values and sizes.
    let (_, _, _, bubble) = find_chart(&mut pres, |c| c.kind.name() == "bubble");
    let data = bubble.data.as_ref().unwrap();
    assert!(data.ranges.series[0].sizes.is_some(), "{data:?}");
    assert_eq!(
        bubble.series[0].sizes.as_ref().map(Vec::len),
        Some(bubble.series[0].values.len())
    );

    // Radar reads categories like a line chart.
    let (_, _, _, radar) = find_chart(&mut pres, |c| c.kind.name() == "radar");
    assert!(radar.data.as_ref().unwrap().ranges.categories.is_some());
}

#[test]
fn set_chart_cells_edits_scatter_bubble_and_combination_charts() {
    let mut pres = corpus("charts-advanced.pptx");

    let (i, slide, shape, scatter) = find_chart(&mut pres, |c| c.kind.name() == "scatter");
    let r = scatter.data.unwrap().ranges.series[0].clone();
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide,
            shape,
            cells: vec![
                cell(
                    &first_cell(r.x.as_deref().unwrap()),
                    ChartCellValue::Number { value: 0.5 },
                ),
                cell(
                    &first_cell(&r.values),
                    ChartCellValue::Number { value: 42.0 },
                ),
            ],
            ranges: None,
        }],
    );
    let c = chart(&mut pres, i, shape);
    assert_eq!(c.series[0].x.as_ref().unwrap()[0], Some(0.5));
    assert_eq!(c.series[0].values[0], Some(42.0));

    let (i, slide, shape, bubble) = find_chart(&mut pres, |c| c.kind.name() == "bubble");
    let r = bubble.data.unwrap().ranges.series[0].clone();
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide,
            shape,
            cells: vec![cell(
                &first_cell(r.sizes.as_deref().unwrap()),
                ChartCellValue::Number { value: 77.0 },
            )],
            ranges: None,
        }],
    );
    assert_eq!(
        chart(&mut pres, i, shape).series[0].sizes.as_ref().unwrap()[0],
        Some(77.0)
    );

    let (i, slide, shape, combo) = find_chart(&mut pres, |c| c.plots.len() == 2);
    let r = combo.data.unwrap().ranges.series[1].clone();
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide,
            shape,
            cells: vec![cell(
                &first_cell(&r.values),
                ChartCellValue::Number { value: 0.25 },
            )],
            ranges: None,
        }],
    );
    let c = chart(&mut pres, i, shape);
    assert_eq!(c.series[1].values[0], Some(0.25));
    assert_eq!(c.series[1].plot, 1, "the line stays the line");
    assert_eq!(c.plots.len(), 2);
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_cells_adds_a_scatter_series_with_its_x_values() {
    let mut pres = corpus("charts-advanced.pptx");
    let (i, slide, shape, scatter) = find_chart(&mut pres, |c| c.kind.name() == "scatter");
    let mut ranges = scatter.data.unwrap().ranges;
    let first = ranges.series[0].clone();
    // A third series reusing the first one's x column, values in column H.
    let rows = first
        .values
        .split(':')
        .map(|c| c.trim_start_matches(char::is_alphabetic).to_owned())
        .collect::<Vec<_>>();
    let values = format!("H{}:H{}", rows[0], rows[rows.len() - 1]);
    let mut cells = vec![cell(
        "H1",
        ChartCellValue::Text {
            text: "Third".into(),
        },
    )];
    let (top, bottom): (u32, u32) = (
        rows[0].parse().unwrap(),
        rows[rows.len() - 1].parse().unwrap(),
    );
    for row in top..=bottom {
        cells.push(cell(
            &format!("H{row}"),
            ChartCellValue::Number {
                value: f64::from(row),
            },
        ));
    }
    ranges.series.push(ChartSeriesRange {
        name: Some("H1".into()),
        values,
        x: first.x.clone(),
        sizes: None,
        series: None,
    });
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide,
            shape,
            cells,
            ranges: Some(ranges),
        }],
    );
    let c = chart(&mut pres, i, shape);
    let third = c.series.last().unwrap();
    assert_eq!(third.name, "Third");
    assert_eq!(
        third.x, c.series[0].x,
        "it shares the first series' x values"
    );
    assert_eq!(third.values[0], Some(f64::from(top)));
    assert_integrity(&mut pres);
}

// ---- setChartData for every chart type -------------------------------------

/// The data a chart shows, as an editor sends it back unchanged, with x
/// values and sizes.
fn shown_xy(c: &ChartOutline) -> (Vec<String>, Vec<ChartSeriesData>) {
    let count = c.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let categories = if c.categories.len() == count {
        c.categories.clone()
    } else {
        (1..=count).map(|i| i.to_string()).collect()
    };
    let series = c
        .series
        .iter()
        .map(|s| ChartSeriesData {
            name: s.name.clone(),
            values: s.values.clone(),
            x: s.x.clone(),
            sizes: s.sizes.clone(),
            plot: None,
        })
        .collect();
    (categories, series)
}

#[test]
fn set_chart_data_edits_scatter_x_and_y_values() {
    let mut pres = corpus("charts-advanced.pptx");
    let (i, slide, shape, scatter) = find_chart(&mut pres, |c| c.kind.name() == "scatter");
    let (categories, mut series) = shown_xy(&scatter);
    series[0].values[0] = Some(9.5);
    if let Some(x) = series[0].x.as_mut() {
        x[1] = Some(1.5);
    }
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide,
            shape,
            categories: categories.clone(),
            series: series.clone(),
        }],
    );
    let c = chart(&mut pres, i, shape);
    assert_eq!(c.series[0].values[0], Some(9.5));
    assert_eq!(c.series[0].x.as_ref().unwrap()[1], Some(1.5));

    // A new series copies the last one's layout, with its own x values.
    let (categories, mut series) = shown_xy(&c);
    let n = series[0].values.len();
    series.push(ChartSeriesData {
        name: "Forecast".into(),
        values: vec![Some(3.0); n],
        x: Some((1..=n).map(|v| Some(v as f64 * 2.0)).collect()),
        ..Default::default()
    });
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide,
            shape,
            categories,
            series,
        }],
    );
    let c = chart(&mut pres, i, shape);
    let last = c.series.last().unwrap();
    assert_eq!(last.name, "Forecast");
    assert_eq!(last.values, vec![Some(3.0); n]);
    assert_eq!(last.x.as_ref().unwrap()[1], Some(4.0));
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_data_adds_bubbles_with_sizes() {
    let mut pres = corpus("charts-advanced.pptx");
    let (i, slide, shape, bubble) = find_chart(&mut pres, |c| c.kind.name() == "bubble");
    let (categories, mut series) = shown_xy(&bubble);
    let n = series[0].values.len();
    series[0].sizes = Some(vec![Some(5.0); n]);
    series.push(ChartSeriesData {
        name: "New".into(),
        values: vec![Some(1.0); n],
        ..Default::default()
    });
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide,
            shape,
            categories,
            series,
        }],
    );
    let c = chart(&mut pres, i, shape);
    assert_eq!(c.series[0].sizes.as_ref().unwrap(), &vec![Some(5.0); n]);
    let last = c.series.last().unwrap();
    assert_eq!(last.name, "New");
    assert_eq!(
        last.sizes.as_ref().unwrap(),
        &vec![Some(1.0); n],
        "1 when none is given"
    );
    assert!(last.x.is_some());
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_data_adds_a_series_to_a_combinations_line() {
    let mut pres = corpus("charts-advanced.pptx");
    let (i, slide, shape, combo) = find_chart(&mut pres, |c| c.plots.len() == 2);
    let (categories, mut series) = shown_xy(&combo);
    let n = categories.len();
    series.push(ChartSeriesData {
        name: "Target margin".into(),
        values: vec![Some(0.2); n],
        plot: Some(1),
        ..Default::default()
    });
    series.push(ChartSeriesData {
        name: "Costs".into(),
        values: vec![Some(50.0); n],
        plot: Some(0),
        ..Default::default()
    });
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide,
            shape,
            categories,
            series,
        }],
    );
    let c = chart(&mut pres, i, shape);
    let plot_of = |name: &str| c.series.iter().find(|s| s.name == name).map(|s| s.plot);
    assert_eq!(plot_of("Target margin"), Some(1));
    assert_eq!(plot_of("Costs"), Some(0));
    assert_eq!(c.plots.len(), 2);

    // A plot index the chart doesn't have is refused.
    let (categories, mut series) = shown_xy(&c);
    series.push(ChartSeriesData {
        name: "Nowhere".into(),
        values: vec![Some(1.0); n],
        plot: Some(7),
        ..Default::default()
    });
    let err = pres
        .apply(
            &[EditOp::SetChartData {
                slide,
                shape,
                categories,
                series,
            }],
            fonts(),
        )
        .unwrap_err();
    assert!(err.to_string().contains("plot 7"), "{err}");
    assert_integrity(&mut pres);
}

// ---- setChartType ------------------------------------------------------------

/// Changes a chart's type.
fn set_type(pres: &mut Presentation, slide: u32, shape: u32, kind: &str, style: Option<&str>) {
    apply(
        pres,
        vec![EditOp::SetChartType {
            slide,
            shape,
            kind: kind.into(),
            grouping: None,
            style: style.map(str::to_owned),
        }],
    );
}

/// A new column chart (North/South/East, series 2024 and 2025) and its part.
fn column_chart() -> (Presentation, u32, String) {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    (pres, shape, part)
}

#[test]
fn set_chart_type_turns_columns_into_scatter_points_and_back() {
    let (mut pres, shape, part) = column_chart();
    let before = chart(&mut pres, 0, shape);
    set_type(&mut pres, 256, shape, "scatter", Some("smoothMarker"));
    let c = chart(&mut pres, 0, shape);
    assert_eq!(c.kind.name(), "scatter");
    assert!(c.editable);
    assert_eq!(c.series[0].values, before.series[0].values);
    let ser = child_names(
        &mut pres,
        &part,
        &["chart", "plotArea", "scatterChart", "ser"],
    );
    assert_eq!(
        ser,
        ["idx", "order", "tx", "spPr", "xVal", "yVal", "smooth"]
    );
    let area = child_names(&mut pres, &part, &["chart", "plotArea"]);
    assert_eq!(area, ["layout", "scatterChart", "valAx", "valAx"]);
    let xml = text_of(&pres, &part);
    assert!(
        xml.contains("<c:scatterStyle val=\"smoothMarker\"/>"),
        "{xml}"
    );
    assert!(xml.contains("<c:smooth val=\"1\"/>"), "{xml}");
    assert!(xml.contains("<c:crossBetween val=\"midCat\"/>"), "{xml}");
    assert_integrity(&mut pres);

    // Markers only hide the line; the data still edits through its cells.
    set_type(&mut pres, 256, shape, "scatter", None);
    assert!(text_of(&pres, &part).contains("<a:noFill/></a:ln>"));
    let c = chart(&mut pres, 0, shape);
    assert!(c.data.is_some(), "the cells stay bound");

    let line = {
        set_type(&mut pres, 256, shape, "line", None);
        chart(&mut pres, 0, shape)
    };
    assert_eq!(line.categories, before.categories);
    assert_eq!(line.series[1].values, before.series[1].values);
    let area = child_names(&mut pres, &part, &["chart", "plotArea"]);
    assert_eq!(area, ["layout", "lineChart", "catAx", "valAx"]);
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_type_gives_new_bubbles_a_size_of_one_in_the_workbook() {
    let (mut pres, shape, part) = column_chart();
    let book = workbook_of(&mut pres, &part);
    set_type(&mut pres, 256, shape, "bubble", None);
    let c = chart(&mut pres, 0, shape);
    assert_eq!(c.kind.name(), "bubble");
    for s in &c.series {
        assert_eq!(s.sizes.as_deref(), Some(&[Some(1.0); 3][..]), "{s:?}");
    }
    let ranges = c.data.unwrap().ranges;
    let sizes: Vec<&str> = ranges
        .series
        .iter()
        .filter_map(|s| s.sizes.as_deref())
        .collect();
    assert_eq!(sizes.len(), 2, "{ranges:?}");
    assert_ne!(sizes[0], sizes[1], "each series its own cells");
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    assert!(sheet.contains("<v>1</v>"), "{sheet}");
    assert_integrity(&mut pres);

    // Back to columns, the sizes go.
    set_type(&mut pres, 256, shape, "column", None);
    assert!(!text_of(&pres, &part).contains("bubbleSize"));
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_type_makes_stock_radar_and_surface_charts() {
    // Four series: open, high, low, close.
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let mut chart_op = new_chart("line", None);
    if let EditOp::AddShape {
        shape: NewShape::Chart { series, .. },
        ..
    } = &mut chart_op
    {
        *series = vec![
            data("Open", &[Some(10.0), Some(12.0), Some(11.0)]),
            data("High", &[Some(14.0), Some(15.0), Some(13.0)]),
            data("Low", &[Some(9.0), Some(11.0), Some(10.0)]),
            data("Close", &[Some(12.0), Some(11.0), Some(12.5)]),
        ];
    }
    let r = apply(&mut pres, vec![chart_op]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    set_type(&mut pres, 256, shape, "stock", None);
    let plot = child_names(&mut pres, &part, &["chart", "plotArea", "stockChart"]);
    assert_eq!(
        plot,
        [
            "ser",
            "ser",
            "ser",
            "ser",
            "hiLowLines",
            "upDownBars",
            "axId",
            "axId"
        ]
    );
    assert_eq!(chart(&mut pres, 0, shape).kind.name(), "stock");
    assert_integrity(&mut pres);

    set_type(&mut pres, 256, shape, "radar", Some("filled"));
    let xml = text_of(&pres, &part);
    assert!(xml.contains("<c:radarStyle val=\"filled\"/>"), "{xml}");
    assert_eq!(chart(&mut pres, 0, shape).kind.name(), "radar");
    assert_integrity(&mut pres);

    set_type(&mut pres, 256, shape, "surface", None);
    let area = child_names(&mut pres, &part, &["chart", "plotArea"]);
    assert_eq!(
        area,
        ["layout", "surface3DChart", "catAx", "valAx", "serAx"]
    );
    assert!(text_of(&pres, &part).contains("<c:view3D>"));
    assert_integrity(&mut pres);
    set_type(&mut pres, 256, shape, "surface", Some("contour"));
    let xml = text_of(&pres, &part);
    assert!(
        xml.contains("<c:surfaceChart>") && xml.contains("<c:rotX val=\"90\"/>"),
        "{xml}"
    );

    set_type(&mut pres, 256, shape, "column", None);
    let xml = text_of(&pres, &part);
    assert!(!xml.contains("view3D") && !xml.contains("serAx"), "{xml}");
    assert_integrity(&mut pres);

    // Two series can't be a stock chart; an unknown style is refused.
    let (mut pres, shape, part) = column_chart();
    let before = text_of(&pres, &part);
    for (kind, style, error) in [
        ("stock", None, "needs 3 series"),
        ("scatter", Some("dots"), "unknown chart style"),
        ("column", Some("smooth"), "no styles"),
    ] {
        let err = pres
            .apply(
                &[EditOp::SetChartType {
                    slide: 256,
                    shape,
                    kind: kind.into(),
                    grouping: None,
                    style: style.map(str::to_owned),
                }],
                fonts(),
            )
            .unwrap_err();
        assert!(err.to_string().contains(error), "{err}");
    }
    assert_eq!(text_of(&pres, &part), before);
}

#[test]
fn set_chart_type_merges_a_combination_into_one_plot() {
    let mut pres = corpus("kitchen-sink-financial.pptx");
    let slide = slide_id(&pres, 3);
    let shape = charts(&mut pres, 3)[0].0;
    let part = chart_part_of(&mut pres, 3, shape);
    let before = charts(&mut pres, 3)[0].1.clone();
    assert_eq!(before.plots.len(), 2);
    set_type(&mut pres, slide, shape, "line", None);
    let c = chart(&mut pres, 3, shape);
    assert_eq!(c.plots.len(), 1);
    assert_eq!(names(&c), names(&before));
    assert_eq!(c.series[1].values, before.series[1].values);
    let area = child_names(&mut pres, &part, &["chart", "plotArea"]);
    let axes: Vec<&String> = area.iter().filter(|n| n.ends_with("Ax")).collect();
    assert_eq!(axes, ["catAx", "valAx"], "the secondary axes go");
    assert_integrity(&mut pres);
}

#[test]
fn set_series_chart_type_builds_and_undoes_a_combination() {
    let (mut pres, shape, part) = column_chart();
    let set = |pres: &mut Presentation, kind: &str, secondary: Option<bool>| {
        apply(
            pres,
            vec![EditOp::SetSeriesChartType {
                slide: 256,
                shape,
                series: 1,
                kind: kind.into(),
                grouping: None,
                secondary_axis: secondary,
            }],
        );
        chart(pres, 0, shape)
    };
    let before = chart(&mut pres, 0, shape);
    let combo = set(&mut pres, "line", Some(true));
    let kinds: Vec<(&str, bool)> = combo
        .plots
        .iter()
        .map(|p| (p.kind.as_str(), p.secondary_axis))
        .collect();
    assert_eq!(kinds, [("column", false), ("line", true)]);
    assert_eq!(combo.series[1].plot, 1);
    assert_eq!(combo.series[1].values, before.series[1].values);
    let area = child_names(&mut pres, &part, &["chart", "plotArea"]);
    assert_eq!(
        area,
        [
            "layout",
            "barChart",
            "lineChart",
            "catAx",
            "valAx",
            "catAx",
            "valAx"
        ]
    );
    let xml = text_of(&pres, &part);
    assert!(xml.contains("<c:crosses val=\"max\"/>"), "{xml}");
    assert!(combo.editable, "a combination with cells edits");
    assert_integrity(&mut pres);

    // On the primary axis as a line, then back to a column: one plain chart.
    let primary = set(&mut pres, "line", Some(false));
    assert_eq!(primary.plots.len(), 2);
    let area = child_names(&mut pres, &part, &["chart", "plotArea"]);
    assert_eq!(area, ["layout", "barChart", "lineChart", "catAx", "valAx"]);
    let plain = set(&mut pres, "column", None);
    assert_eq!(plain.plots.len(), 1);
    assert_eq!(plain.series, before.series);
    assert_integrity(&mut pres);

    // Only bar, column, line, and area series combine.
    let err = pres
        .apply(
            &[EditOp::SetSeriesChartType {
                slide: 256,
                shape,
                series: 0,
                kind: "pie".into(),
                grouping: None,
                secondary_axis: None,
            }],
            fonts(),
        )
        .unwrap_err();
    assert!(
        err.to_string().contains("bar, column, line, or area"),
        "{err}"
    );
}

#[test]
fn set_chart_type_turns_pie_percentages_into_values() {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("pie", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    // Pie labels as PowerPoint writes them: percentages at the best fit,
    // with leader lines, one point labelled with its category too.
    let labels = "<c:dLbls><c:dLbl><c:idx val=\"1\"/><c:dLblPos val=\"bestFit\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"1\"/><c:showSerName val=\"0\"/><c:showPercent val=\"1\"/><c:showBubbleSize val=\"0\"/></c:dLbl><c:numFmt formatCode=\"0.0%\" sourceLinked=\"0\"/><c:dLblPos val=\"bestFit\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"1\"/><c:showBubbleSize val=\"0\"/><c:showLeaderLines val=\"1\"/></c:dLbls>";
    edit_chart_xml(&mut pres, &part, |x| {
        let at = x.find("<c:cat>").unwrap();
        format!("{}{labels}{}", &x[..at], &x[at..])
    });
    apply(
        &mut pres,
        vec![EditOp::SetChartType {
            slide: 256,
            shape,
            kind: "bar".into(),
            grouping: None,
            style: None,
        }],
    );
    let xml = text_of(&pres, &part);
    let series_labels = &xml[xml.find("<c:dLbls>").unwrap()..xml.find("</c:dLbls>").unwrap()];
    assert!(
        !series_labels.contains("<c:showPercent val=\"1\"/>"),
        "{series_labels}"
    );
    assert!(!series_labels.contains("0.0%"), "{series_labels}");
    assert!(!series_labels.contains("dLblPos"), "{series_labels}");
    assert!(!series_labels.contains("LeaderLines"), "{series_labels}");
    // The series' labels show the value; the point keeps its category alone.
    assert!(
        series_labels.ends_with("<c:showVal val=\"1\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/>"),
        "{series_labels}"
    );
    assert!(
        series_labels.contains("<c:showVal val=\"0\"/><c:showCatName val=\"1\"/>"),
        "{series_labels}"
    );
    assert!(chart(&mut pres, 0, shape).data_labels);
    assert_integrity(&mut pres);

    // Back to a pie, the value labels stay values.
    apply(
        &mut pres,
        vec![EditOp::SetChartType {
            slide: 256,
            shape,
            kind: "pie".into(),
            grouping: None,
            style: None,
        }],
    );
    let xml = text_of(&pres, &part);
    assert!(xml.contains("<c:showVal val=\"1\"/>"), "{xml}");
    assert_integrity(&mut pres);
}

#[test]
fn set_chart_type_round_trips_column_line_pie_bar() {
    let mut pres = corpus("charts-basic.pptx");
    let slide = slide_id(&pres, COLUMN_SLIDE);
    let shape = charts(&mut pres, COLUMN_SLIDE)[0].0;
    let part = chart_part_of(&mut pres, COLUMN_SLIDE, shape);
    let frame = frame_of(&mut pres, COLUMN_SLIDE, shape);
    let before = chart(&mut pres, COLUMN_SLIDE, shape);
    let set = |pres: &mut Presentation, kind: &str, grouping: Option<&str>| {
        let r = apply(
            pres,
            vec![EditOp::SetChartType {
                slide,
                shape,
                kind: kind.into(),
                grouping: grouping.map(str::to_owned),
                style: None,
            }],
        );
        assert_eq!(r.changed_slides, [slide]);
        let c = chart(pres, COLUMN_SLIDE, shape);
        assert_eq!(c.kind.name(), kind);
        assert_eq!(c.series, before.series, "data survives a type change");
        assert_eq!(c.categories, before.categories);
        assert!(c.editable);
        assert!(inked(pres, COLUMN_SLIDE, &frame) > 500, "{kind} renders");
        assert_integrity(pres);
        c
    };

    let line = set(&mut pres, "line", None);
    assert_eq!(line.grouping.as_ref().map(|n| n.name()), Some("standard"));
    let ser = child_names(&mut pres, &part, &["chart", "plotArea", "lineChart", "ser"]);
    assert_eq!(
        ser,
        ["idx", "order", "tx", "marker", "cat", "val", "smooth"]
    );
    let plot = child_names(&mut pres, &part, &["chart", "plotArea", "lineChart"]);
    assert_eq!(
        plot,
        [
            "grouping",
            "varyColors",
            "ser",
            "ser",
            "dLbls",
            "marker",
            "axId",
            "axId"
        ]
    );

    let pie = set(&mut pres, "pie", None);
    assert_eq!(pie.grouping, None);
    let area = child_names(&mut pres, &part, &["chart", "plotArea"]);
    assert_eq!(area, ["pieChart"], "pies have no axes");
    let plot = child_names(&mut pres, &part, &["chart", "plotArea", "pieChart"]);
    assert_eq!(plot, ["varyColors", "ser", "ser", "dLbls", "firstSliceAng"]);
    assert!(text_of(&pres, &part).contains("<c:varyColors val=\"1\"/>"));

    let bar = set(&mut pres, "bar", None);
    assert_eq!(bar.grouping.as_ref().map(|n| n.name()), Some("clustered"));
    let area = child_names(&mut pres, &part, &["chart", "plotArea"]);
    assert_eq!(area, ["barChart", "catAx", "valAx"]);
    let ser = child_names(&mut pres, &part, &["chart", "plotArea", "barChart", "ser"]);
    assert_eq!(
        ser,
        ["idx", "order", "tx", "invertIfNegative", "cat", "val"]
    );
    let xml = text_of(&pres, &part);
    assert!(xml.contains("<c:barDir val=\"bar\"/>"), "{xml}");
    let doc = pres.xml(&part).unwrap();
    let pos = |axis: &str| {
        let area = doc
            .path(doc.root(), crate::xml::Ns::C, &["chart", "plotArea"])
            .unwrap();
        let ax = doc.child(area, crate::xml::Ns::C, axis).unwrap();
        chart::child_val(&doc, ax, "axPos").unwrap().to_owned()
    };
    assert_eq!(
        (pos("catAx"), pos("valAx")),
        ("l".to_owned(), "b".to_owned())
    );

    let stacked = set(&mut pres, "column", Some("percentStacked"));
    assert_eq!(
        stacked.grouping.as_ref().map(|n| n.name()),
        Some("percentStacked")
    );
    let plot = child_names(&mut pres, &part, &["chart", "plotArea", "barChart"]);
    assert_eq!(
        plot,
        [
            "barDir",
            "grouping",
            "varyColors",
            "ser",
            "ser",
            "dLbls",
            "gapWidth",
            "overlap",
            "axId",
            "axId"
        ]
    );
    let xml = text_of(&pres, &part);
    assert!(xml.contains("<c:overlap val=\"100\"/>"));
    assert!(
        xml.contains("<c:numFmt formatCode=\"0%\" sourceLinked=\"0\"/>"),
        "{xml}"
    );
    let doc = pres.xml(&part).unwrap();
    let area = doc
        .path(doc.root(), crate::xml::Ns::C, &["chart", "plotArea"])
        .unwrap();
    let cat = doc.child(area, crate::xml::Ns::C, "catAx").unwrap();
    assert_eq!(
        chart::child_val(&doc, cat, "axPos"),
        Some("b"),
        "columns put categories below"
    );

    let clustered = set(&mut pres, "column", Some("clustered"));
    assert_eq!(
        clustered.grouping.as_ref().map(|n| n.name()),
        Some("clustered")
    );
    let xml = text_of(&pres, &part);
    assert!(!xml.contains("0%") && !xml.contains("<c:overlap"), "{xml}");
    let doughnut = set(&mut pres, "doughnut", None);
    assert_eq!(doughnut.grouping, None);
    assert!(text_of(&pres, &part).contains("<c:holeSize val=\"50\"/>"));
    let area_chart = set(&mut pres, "area", Some("stacked"));
    assert_eq!(
        area_chart.grouping.as_ref().map(|n| n.name()),
        Some("stacked")
    );

    let err = pres
        .apply(
            &[EditOp::SetChartType {
                slide,
                shape,
                kind: "funnel".into(),
                grouping: None,
                style: None,
            }],
            fonts(),
        )
        .unwrap_err();
    assert!(err.to_string().contains("funnel"), "{err}");
}

#[test]
fn line_series_take_their_fill_color_to_the_line_and_back() {
    let mut pres = corpus("kitchen-sink-financial.pptx");
    let slide = slide_id(&pres, 6);
    let shape = charts(&mut pres, 6)[0].0;
    apply(
        &mut pres,
        vec![EditOp::SetChartType {
            slide,
            shape,
            kind: "line".into(),
            grouping: None,
            style: None,
        }],
    );
    let c = chart(&mut pres, 6, shape);
    assert_eq!(
        c.grouping.as_ref().map(|n| n.name()),
        Some("stacked"),
        "the grouping carries over"
    );
    assert_eq!(c.series[1].color.as_deref(), Some("#70AD47"));
    apply(
        &mut pres,
        vec![EditOp::SetChartType {
            slide,
            shape,
            kind: "column".into(),
            grouping: Some("clustered".into()),
            style: None,
        }],
    );
    let c = chart(&mut pres, 6, shape);
    assert_eq!(c.series[1].color.as_deref(), Some("#70AD47"));
    assert_eq!(c.grouping.as_ref().map(|n| n.name()), Some("clustered"));
    let part = chart_part_of(&mut pres, 6, shape);
    assert!(
        !text_of(&pres, &part).contains("<c:overlap"),
        "clustered bars do not overlap"
    );
    assert_integrity(&mut pres);
}

// ---- formatChart -------------------------------------------------------------

fn format(pres: &mut Presentation, slide: u32, shape: u32, op: FormatArgs) -> Result<EditResult> {
    pres.apply(
        &[EditOp::FormatChart {
            slide,
            shape,
            title: op.title.map(str::to_owned),
            legend: op.legend.map(str::to_owned),
            data_labels: op.data_labels,
            series_colors: op.colors.map(|c| {
                c.iter()
                    .map(|(series, color)| ChartSeriesColor {
                        series: *series,
                        color: (*color).to_owned(),
                    })
                    .collect()
            }),
        }],
        fonts(),
    )
}

#[derive(Default)]
struct FormatArgs<'a> {
    title: Option<&'a str>,
    legend: Option<&'a str>,
    data_labels: Option<bool>,
    colors: Option<&'a [(u32, &'a str)]>,
}

#[test]
fn format_chart_title_legend_labels_and_colors() {
    let mut pres = corpus("charts-basic.pptx");
    let slide = slide_id(&pres, COLUMN_SLIDE);
    let shape = charts(&mut pres, COLUMN_SLIDE)[0].0;
    let part = chart_part_of(&mut pres, COLUMN_SLIDE, shape);

    let args = FormatArgs {
        title: Some("Revenue by quarter"),
        legend: Some("topRight"),
        data_labels: Some(false),
        colors: Some(&[(0, "FF0000"), (1, "accent6")]),
    };
    let r = format(&mut pres, slide, shape, args).unwrap();
    assert_eq!(r.changed_slides, [slide]);
    let c = chart(&mut pres, COLUMN_SLIDE, shape);
    assert_eq!(c.title.as_deref(), Some("Revenue by quarter"));
    assert_eq!(c.legend.as_ref().map(|n| n.name()), Some("topRight"));
    assert!(!c.data_labels);
    assert_eq!(c.series[0].color.as_deref(), Some("#FF0000"));
    assert!(c.series[1].color.is_some());
    let xml = text_of(&pres, &part);
    assert!(
        xml.contains("<a:r><a:rPr sz=\"1400\"/><a:t>Revenue by quarter</a:t></a:r>"),
        "the title keeps its run formatting: {xml}"
    );
    assert!(xml.contains("<c:legendPos val=\"tr\"/>"), "{xml}");
    assert!(xml.contains("<a:schemeClr val=\"accent6\"/>"), "{xml}");
    assert_integrity(&mut pres);

    let args = FormatArgs {
        title: Some(""),
        legend: Some("none"),
        data_labels: Some(true),
        ..Default::default()
    };
    format(&mut pres, slide, shape, args).unwrap();
    let c = chart(&mut pres, COLUMN_SLIDE, shape);
    assert_eq!((c.title, c.legend), (None, None));
    assert!(c.data_labels);
    let xml = text_of(&pres, &part);
    assert!(xml.contains("<c:autoTitleDeleted val=\"1\"/>") && !xml.contains("<c:title>"));
    let ser = child_names(
        &mut pres,
        &part,
        &["chart", "plotArea", "barChart", "ser", "dLbls"],
    );
    assert_eq!(
        ser,
        [
            "showLegendKey",
            "showVal",
            "showCatName",
            "showSerName",
            "showPercent",
            "showBubbleSize"
        ]
    );
    assert_integrity(&mut pres);

    // A new title and legend on a chart without them.
    let units_slide = slide_id(&pres, 1);
    let units = charts(&mut pres, 1)[0].0;
    let args = FormatArgs {
        title: Some("Two\nlines"),
        legend: Some("bottom"),
        ..Default::default()
    };
    format(&mut pres, units_slide, units, args).unwrap();
    let c = chart(&mut pres, 1, units);
    assert_eq!(c.title.as_deref(), Some("Two\nlines"));
    assert_eq!(c.legend.as_ref().map(|n| n.name()), Some("bottom"));
    // Lines are colored by their line.
    let line = charts(&mut pres, 1)[1].0;
    let args = FormatArgs {
        colors: Some(&[(1, "00AA00")]),
        ..Default::default()
    };
    format(&mut pres, units_slide, line, args).unwrap();
    assert_eq!(
        chart(&mut pres, 1, line).series[1].color.as_deref(),
        Some("#00AA00")
    );
    let line_part = chart_part_of(&mut pres, 1, line);
    let xml = text_of(&pres, &line_part);
    assert!(xml.contains("<a:ln"), "{xml}");
    assert_integrity(&mut pres);

    for bad in [
        FormatArgs {
            legend: Some("middle"),
            ..Default::default()
        },
        FormatArgs {
            colors: Some(&[(9, "FF0000")]),
            ..Default::default()
        },
        FormatArgs {
            colors: Some(&[(0, "red")]),
            ..Default::default()
        },
    ] {
        assert!(format(&mut pres, slide, shape, bad).is_err());
    }
    // Not a chart.
    let mut plain = Presentation::open(deck(&[&crate::test_support::text_box(
        2, 0, 0, 100, 100, "",
    )]))
    .unwrap();
    let err = format(&mut plain, 256, 2, FormatArgs::default()).unwrap_err();
    assert!(err.to_string().contains("not a chart"), "{err}");
}

// ---- new charts --------------------------------------------------------------

fn new_chart(kind: &str, grouping: Option<&str>) -> EditOp {
    EditOp::AddShape {
        slide: 256,
        shape: NewShape::Chart {
            chart_type: kind.into(),
            grouping: grouping.map(str::to_owned),
            categories: strings(&["North", "South", "East"]),
            series: vec![
                data("2024", &[Some(10.0), Some(20.0), Some(15.0)]),
                data("2025", &[Some(12.0), None, Some(18.0)]),
            ],
            title: Some("Sales".into()),
        },
        x: 40.0,
        y: 40.0,
        w: 480.0,
        h: 300.0,
    }
}

#[test]
fn add_chart_creates_the_chart_its_workbook_and_frame() {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    assert_eq!(r.changed_slides, [256]);
    let c = chart(&mut pres, 0, shape);
    assert_eq!(
        (
            c.kind.name(),
            c.grouping.as_ref().map(|n| n.name()),
            c.title.as_deref()
        ),
        ("column", Some("clustered"), Some("Sales"))
    );
    assert_eq!(c.categories, ["North", "South", "East"]);
    assert_eq!(names(&c), ["2024", "2025"]);
    assert_eq!(c.series[1].values, [Some(12.0), None, Some(18.0)]);
    assert_eq!(c.legend.as_ref().map(|n| n.name()), Some("bottom"));
    assert!(c.editable && !c.data_labels);
    assert_eq!(c.series[0].color.as_deref(), Some("#4472C4"), "accent 1");
    assert_eq!(c.series[1].color.as_deref(), Some("#ED7D31"), "accent 2");
    let frame = frame_of(&mut pres, 0, shape);
    assert_eq!(frame.name, format!("Chart {}", shape - 1));
    assert_eq!(
        (frame.x, frame.y, frame.w, frame.h),
        (40.0, 40.0, 480.0, 300.0)
    );
    assert!(inked(&mut pres, 0, &frame) > 2_000);

    let part = chart_part_of(&mut pres, 0, shape);
    assert_eq!(part, "/ppt/charts/chart1.xml");
    assert_eq!(
        pres.pkg.content_type(&part),
        Some(chart::CHART_CONTENT_TYPE)
    );
    let book = workbook_of(&mut pres, &part);
    assert_eq!(book, "/ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx");
    assert_eq!(pres.pkg.content_type(&book), Some(chart::XLSX_CONTENT_TYPE));
    let slide_rels = pres.part_rels("/ppt/slides/slide1.xml").unwrap();
    assert!(
        slide_rels
            .iter()
            .any(|r| r.rel_type == crate::opc::rel_type::CHART && slide_rels.resolve(r) == part)
    );
    let xml = text_of(&pres, &part);
    for expected in [
        "<c:externalData r:id=\"rId1\"><c:autoUpdate val=\"0\"/></c:externalData>",
        "<c:roundedCorners val=\"0\"/>",
        "<c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/>",
        "<c:f>Sheet1!$C$2:$C$4</c:f>",
    ] {
        assert!(xml.contains(expected), "{expected} in {xml}");
    }
    let chart_children = child_names(&mut pres, &part, &["chart"]);
    assert_eq!(
        chart_children,
        [
            "title",
            "autoTitleDeleted",
            "plotArea",
            "legend",
            "plotVisOnly",
            "dispBlanksAs"
        ]
    );
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    assert!(
        sheet.contains("<c r=\"C1\" t=\"inlineStr\"><is><t>2025</t></is></c>"),
        "{sheet}"
    );
    assert!(sheet.contains("<c r=\"B3\"><v>20</v></c>"), "{sheet}");

    let mut reopened = assert_integrity(&mut pres);
    assert_eq!(chart(&mut reopened, 0, shape), c);

    // The new chart takes data edits like any other.
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories: strings(&["Q1"]),
            series: vec![data("Only", &[Some(5.0)])],
        }],
    );
    let c = chart(&mut pres, 0, shape);
    assert_eq!((c.categories.len(), names(&c)), (1, vec!["Only"]));
    assert_eq!(c.title.as_deref(), Some("Sales"));
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    assert!(sheet.contains("<dimension ref=\"A1:B2\"/>"), "{sheet}");
    assert_integrity(&mut pres);
}

#[test]
fn add_chart_supports_every_type() {
    for (kind, grouping) in [
        ("bar", Some("stacked")),
        ("line", None),
        ("pie", None),
        ("doughnut", None),
        ("area", Some("percentStacked")),
        ("column", Some("stacked")),
    ] {
        let mut pres = Presentation::open(deck(&[""])).unwrap();
        let r = apply(&mut pres, vec![new_chart(kind, grouping)]);
        let shape = r.created[0].shape.unwrap();
        let c = chart(&mut pres, 0, shape);
        assert_eq!(c.kind.name(), kind);
        if let Some(g) = grouping {
            assert_eq!(c.grouping.as_ref().map(|n| n.name()), Some(g));
        }
        assert_eq!(c.series.len(), 2);
        let frame = frame_of(&mut pres, 0, shape);
        assert!(inked(&mut pres, 0, &frame) > 2_000, "{kind}");
        assert_integrity(&mut pres);
    }
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    for bad in [
        new_chart("radar", None),
        new_chart("column", Some("sideways")),
    ] {
        assert!(pres.apply(&[bad], fonts()).is_err());
    }
    let empty = EditOp::AddShape {
        slide: 256,
        shape: NewShape::Chart {
            chart_type: "column".into(),
            grouping: None,
            categories: Vec::new(),
            series: Vec::new(),
            title: None,
        },
        x: 0.0,
        y: 0.0,
        w: 100.0,
        h: 100.0,
    };
    assert!(pres.apply(&[empty], fonts()).is_err());
    assert!(
        pres.pkg.part_names().all(|n| !n.contains("/charts/")),
        "failed batches leave nothing"
    );
}

#[test]
fn deleting_a_new_chart_removes_its_parts() {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    apply(&mut pres, vec![EditOp::DeleteShape { slide: 256, shape }]);
    assert!(
        pres.pkg
            .part_names()
            .all(|n| !n.contains("/charts/") && !n.contains("/embeddings/")),
        "{:?}",
        pres.pkg.part_names().collect::<Vec<_>>()
    );
    assert_integrity(&mut pres);
}

#[test]
fn duplicated_charts_get_their_own_parts() {
    let mut pres = corpus("charts-basic.pptx");
    let slide = slide_id(&pres, COLUMN_SLIDE);
    let shape = charts(&mut pres, COLUMN_SLIDE)[0].0;
    let original = chart(&mut pres, COLUMN_SLIDE, shape);
    // Data edited earlier in the same batch reaches the copy.
    let r = apply(
        &mut pres,
        vec![
            EditOp::SetChartData {
                slide,
                shape,
                categories: strings(&["A", "B"]),
                series: vec![data("S", &[Some(1.0), Some(2.0)])],
            },
            EditOp::DuplicateShape {
                slide,
                shape,
                dx: 20.0,
                dy: 20.0,
            },
        ],
    );
    let copy = r.created[0].shape.unwrap();
    let edited = chart(&mut pres, COLUMN_SLIDE, shape);
    let copied = chart(&mut pres, COLUMN_SLIDE, copy);
    assert_ne!(
        copied.data.as_ref().map(|d| &d.workbook),
        edited.data.as_ref().map(|d| &d.workbook),
        "the copy has its own workbook"
    );
    let same_data = |c: ChartOutline| ChartOutline { data: None, ..c };
    assert_eq!(same_data(copied), same_data(edited.clone()));
    assert_ne!(edited, original);
    let (a, b) = (
        chart_part_of(&mut pres, COLUMN_SLIDE, shape),
        chart_part_of(&mut pres, COLUMN_SLIDE, copy),
    );
    assert_ne!(a, b);
    assert_ne!(workbook_of(&mut pres, &a), workbook_of(&mut pres, &b));
    apply(
        &mut pres,
        vec![EditOp::SetChartType {
            slide,
            shape: copy,
            kind: "line".into(),
            grouping: None,
            style: None,
        }],
    );
    assert_eq!(chart(&mut pres, COLUMN_SLIDE, shape).kind.name(), "column");
    assert_eq!(chart(&mut pres, COLUMN_SLIDE, copy).kind.name(), "line");
    assert_integrity(&mut pres);
}

#[test]
fn malformed_charts_fail_without_panicking() {
    let c_ns = "xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"";
    let cases = [
        format!("<c:chartSpace {c_ns}><c:chart/></c:chartSpace>"),
        format!("<c:chartSpace {c_ns}/>"),
        format!("<c:other {c_ns}/>"),
        format!(
            "<c:chartSpace {c_ns}><c:chart><c:plotArea><c:barChart><c:ser><c:idx val=\"9223372036854775807\"/><c:order val=\"x\"/><c:val><c:numLit><c:ptCount val=\"-4\"/><c:pt idx=\"99999\"><c:v>nan</c:v></c:pt></c:numLit></c:val></c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>"
        ),
        format!(
            "<c:chartSpace {c_ns}><c:chart><c:plotArea><c:lineChart><c:ser><c:idx val=\"0\"/></c:ser></c:lineChart></c:plotArea></c:chart></c:chartSpace>"
        ),
    ];
    for (k, xml) in cases.iter().enumerate() {
        let mut pres = Presentation::open(deck(&[""])).unwrap();
        let r = apply(&mut pres, vec![new_chart("column", None)]);
        let shape = r.created[0].shape.unwrap();
        let part = chart_part_of(&mut pres, 0, shape);
        pres.pkg.write(&part, xml.as_bytes().to_vec(), None);
        pres.forget(&part);
        // Outlines and renders survive whatever the part holds.
        pres.slide_outline(0).unwrap();
        pres.render_slide(0, 200, fonts()).unwrap();
        let ops = [
            EditOp::SetChartData {
                slide: 256,
                shape,
                categories: strings(&["A", "B"]),
                series: vec![data("S", &[Some(1.0)]), data("T", &[Some(2.0)])],
            },
            EditOp::SetChartType {
                slide: 256,
                shape,
                kind: "pie".into(),
                grouping: None,
                style: None,
            },
            EditOp::FormatChart {
                slide: 256,
                shape,
                title: Some("T".into()),
                legend: Some("left".into()),
                data_labels: Some(true),
                series_colors: Some(vec![ChartSeriesColor {
                    series: 0,
                    color: "accent2".into(),
                }]),
            },
        ];
        for op in ops {
            if pres.apply(std::slice::from_ref(&op), fonts()).is_ok() {
                pres.slide_outline(0).unwrap();
                pres.render_slide(0, 200, fonts()).unwrap();
            }
        }
        if k == 3 {
            // A series with only literal values is editable; its huge index does not overflow.
            let c = chart(&mut pres, 0, shape);
            assert_eq!(c.series.len(), 2, "{c:?}");
        }
    }
}

#[test]
fn chart_edits_undo_and_redo() {
    let mut editor = Editor::new(corpus("charts-basic.pptx"));
    let slide = slide_id(editor.presentation(), COLUMN_SLIDE);
    let shape = charts(editor.presentation_mut(), COLUMN_SLIDE)[0].0;
    let before = chart(editor.presentation_mut(), COLUMN_SLIDE, shape);
    editor
        .apply(
            &[EditOp::SetChartType {
                slide,
                shape,
                kind: "pie".into(),
                grouping: None,
                style: None,
            }],
            None,
            fonts(),
        )
        .unwrap();
    assert!(editor.can_undo());
    let undone = editor.undo().unwrap();
    assert_eq!(undone.changed_slides, [slide]);
    assert_eq!(
        chart(editor.presentation_mut(), COLUMN_SLIDE, shape),
        before
    );
    editor.redo().unwrap();
    assert_eq!(
        chart(editor.presentation_mut(), COLUMN_SLIDE, shape)
            .kind
            .name(),
        "pie"
    );
}

#[test]
fn new_charts_travel_through_the_collaboration_maps() {
    let mut seeding = Presentation::open(deck(&[""])).unwrap();
    seeding.enable_collab(1);
    let entries = Entries::from_changes(&seeding.collab_changes().unwrap()).unwrap();
    // The peer that enabled collaboration adds a chart.
    let mut a = seeding;
    let r = apply(&mut a, vec![new_chart("line", None)]);
    let shape = r.created[0].shape.unwrap();
    let changes = a.collab_changes().unwrap();
    let part_change = |prefix: &str| {
        changes
            .iter()
            .filter_map(CollabChange::entry)
            .find(|c| c.container == container::PARTS && c.key.starts_with(prefix))
            .and_then(|c| c.value.clone())
            .unwrap_or_else(|| panic!("no {prefix} entry in {changes:#?}"))
    };
    assert!(part_change("/ppt/charts/chart").contains("<c:lineChart>"));
    assert!(part_change("/ppt/embeddings/Microsoft_Excel_Worksheet").starts_with("b64:"));
    assert!(
        changes
            .iter()
            .filter_map(CollabChange::entry)
            .any(|c| c.container == container::TYPES
                && c.value.as_deref() == Some(chart::CHART_CONTENT_TYPE))
    );
    let expected = chart(&mut a, 0, shape);

    // A peer opening the merged maps sees the chart.
    let mut merged = entries.clone();
    merged.apply(&changes).unwrap();
    let mut b = Presentation::from_entries(merged, 3).unwrap();
    assert_eq!(chart(&mut b, 0, shape), expected);
    assert_integrity(&mut b);
    // So does a peer applying the changes live.
    let mut c = Presentation::from_entries(entries, 4).unwrap();
    let result = c.apply_collab_changes(&changes).unwrap();
    assert_eq!(result.changed_slides, [256]);
    assert_eq!(chart(&mut c, 0, shape), expected);

    // Later data edits travel as the chart part and the workbook.
    apply(
        &mut a,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories: strings(&["X"]),
            series: vec![data("Y", &[Some(1.0)])],
        }],
    );
    let changes = a.collab_changes().unwrap();
    let keys: Vec<&str> = changes
        .iter()
        .filter_map(CollabChange::entry)
        .map(|c| c.key.as_str())
        .collect();
    assert_eq!(changes.len(), 2, "{keys:?}");
    c.apply_collab_changes(&changes).unwrap();
    assert_eq!(chart(&mut c, 0, shape).categories, ["X"]);
}

#[test]
fn chart_ops_read_their_json() {
    let ops: Vec<EditOp> = serde_json::from_str(
        r#"[{"op":"setChartData","slide":256,"shape":2,"categories":["A","B"],"series":[{"name":"S","values":[1,null]}]},
        {"op":"setChartType","slide":256,"shape":2,"kind":"pie","grouping":null},
        {"op":"setChartType","slide":256,"shape":2,"kind":"column"},
        {"op":"formatChart","slide":256,"shape":2,"title":"T","legend":"bottom","dataLabels":true,"seriesColors":[{"series":0,"color":"accent2"}]},
        {"op":"formatChart","slide":256,"shape":2,"legend":"none"},
        {"op":"addShape","slide":256,"shape":{"kind":"chart","chartType":"column","grouping":"stacked","categories":["A"],"series":[{"name":"S","values":[1]}],"title":null},"x":0,"y":0,"w":100,"h":100}]"#,
    )
    .unwrap();
    assert_eq!(ops.len(), 6);
    assert!(matches!(
        &ops[0],
        EditOp::SetChartData { series, .. } if series[0].values == [Some(1.0), None]
    ));
    assert!(matches!(
        &ops[3],
        EditOp::FormatChart { data_labels: Some(true), series_colors: Some(c), .. } if c[0].color == "accent2"
    ));
    assert!(matches!(
        &ops[5],
        EditOp::AddShape { shape: NewShape::Chart { chart_type, .. }, .. } if chart_type == "column"
    ));
    let json = serde_json::to_value(&ops[3]).unwrap();
    assert_eq!(json["op"], "formatChart");
    assert_eq!(json["dataLabels"], true);
    assert_eq!(json["seriesColors"][0]["series"], 0);
    let json = serde_json::to_value(&ops[5]).unwrap();
    assert_eq!(json["shape"]["kind"], "chart");
    assert_eq!(json["shape"]["chartType"], "column");
    assert!(
        serde_json::from_str::<EditOp>(r#"{"op":"formatChart","slide":1,"shape":2,"labels":true}"#)
            .is_err()
    );
}

#[cfg(feature = "schema")]
#[test]
fn chart_op_schemas_use_the_json_names() {
    let schema = serde_json::to_string(&schemars::schema_for!(Vec<EditOp>)).unwrap();
    for name in [
        "\"setChartData\"",
        "\"setChartType\"",
        "\"formatChart\"",
        "\"chartType\"",
        "\"dataLabels\"",
        "\"seriesColors\"",
    ] {
        assert!(schema.contains(name), "{name}");
    }
    assert!(!schema.contains("chart_type") && !schema.contains("series_colors"));
}

/// Applies `ops` and returns the error's text.
fn refused(pres: &mut Presentation, ops: Vec<EditOp>) -> String {
    pres.apply(&ops, fonts()).unwrap_err().to_string()
}

#[test]
fn set_chart_cells_keeps_the_series_a_range_names() {
    // Series idx 2 reads row 2, idx 0 row 3. Removing the first keeps the
    // second's node (its plot and formatting), not the first's.
    let (mut pres, shape, part, _) = rows_chart();
    let mut second = range(Some("A3"), "B3:E3");
    second.series = Some(1);
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![],
            ranges: Some(ChartDataRanges {
                categories: Some("B1:E1".into()),
                series: vec![second.clone()],
            }),
        }],
    );
    let xml = text_of(&pres, &part);
    assert!(xml.contains("<c:idx val=\"0\"/>"), "{xml}");
    assert!(!xml.contains("<c:idx val=\"2\"/>"), "{xml}");
    let c = chart(&mut pres, 0, shape);
    assert_eq!(c.series[0].values[0], Some(-1.0));

    for (n, expected) in [(Some(5), "no series 5"), (Some(0), "two ranges")] {
        let mut extra = range(None, "B3:E3");
        extra.series = n;
        let mut first = second.clone();
        first.series = Some(0);
        let err = refused(
            &mut pres,
            vec![EditOp::SetChartCells {
                slide: 256,
                shape,
                cells: vec![],
                ranges: Some(ChartDataRanges {
                    categories: Some("B1:E1".into()),
                    series: vec![first, extra],
                }),
            }],
        );
        assert!(err.contains(expected), "{expected}: {err}");
    }
}

#[test]
fn set_chart_cells_refuses_ranges_longer_than_a_chart() {
    let (mut pres, shape, _, _) = rows_chart();
    let err = refused(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![],
            ranges: Some(ChartDataRanges {
                categories: None,
                series: vec![range(None, "B2:B1048576")],
            }),
        }],
    );
    assert!(err.contains("longer than"), "{err}");
}

#[test]
fn set_chart_cells_drops_x_values_a_range_leaves_out() {
    let mut pres = corpus("charts-advanced.pptx");
    let (i, slide, shape, scatter) = find_chart(&mut pres, |c| c.kind.name() == "scatter");
    let mut ranges = scatter.data.unwrap().ranges;
    ranges.series[0].x = None;
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide,
            shape,
            cells: vec![],
            ranges: Some(ranges),
        }],
    );
    let c = chart(&mut pres, i, shape);
    let ranges = c.data.unwrap().ranges;
    assert!(ranges.series[0].x.is_none(), "{ranges:?}");
    assert!(ranges.series[1].x.is_some(), "{ranges:?}");

    let (_, slide, shape, bubble) = find_chart(&mut pres, |c| c.kind.name() == "bubble");
    let mut ranges = bubble.data.unwrap().ranges;
    ranges.series[0].sizes = None;
    let err = refused(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide,
            shape,
            cells: vec![],
            ranges: Some(ranges),
        }],
    );
    assert!(err.contains("bubble sizes"), "{err}");
    assert_integrity(&mut pres);
}

#[test]
fn scatter_charts_with_a_literal_title_find_their_sheet() {
    let mut pres = corpus("charts-advanced.pptx");
    let (i, _, shape, _) = find_chart(&mut pres, |c| c.kind.name() == "scatter");
    let part = chart_part_of(&mut pres, i, shape);
    edit_chart_xml(&mut pres, &part, |xml| {
        let mut out = String::new();
        let mut rest = xml.as_str();
        while let Some(start) = rest.find("<c:tx><c:strRef>") {
            let end = start + rest[start..].find("</c:tx>").unwrap() + "</c:tx>".len();
            out.push_str(&rest[..start]);
            out.push_str("<c:tx><c:v>Named</c:v></c:tx>");
            rest = &rest[end..];
        }
        out.push_str(rest);
        out
    });
    let mut pres = assert_integrity(&mut pres);
    let c = chart(&mut pres, i, shape);
    let data = c.data.expect("the x and y values name the sheet");
    assert!(data.ranges.series.iter().all(|s| s.name.is_none()));
}

#[test]
fn literal_values_keep_the_charts_own_data() {
    // Names in cells, values the chart holds itself: no grid, and data edits
    // rewrite the chart's values.
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    edit_chart_xml(&mut pres, &part, |xml| {
        let mut out = String::new();
        let mut rest = xml.as_str();
        while let Some(start) = rest.find("<c:val>") {
            let end = start + rest[start..].find("</c:val>").unwrap() + "</c:val>".len();
            out.push_str(&rest[..start]);
            out.push_str("<c:val><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val=\"3\"/><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>2</c:v></c:pt><c:pt idx=\"2\"><c:v>3</c:v></c:pt></c:numLit></c:val>");
            rest = &rest[end..];
        }
        out.push_str(rest);
        out
    });
    let c = chart(&mut pres, 0, shape);
    assert!(c.data.is_none(), "{:?}", c.data);
    let (categories, mut series) = shown(&c);
    series[0].values[0] = Some(9.0);
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories,
            series,
        }],
    );
    assert_eq!(chart(&mut pres, 0, shape).series[0].values[0], Some(9.0));
    assert_integrity(&mut pres);
}

#[test]
fn plots_reading_different_categories_are_not_edited_as_one() {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    edit_chart_xml(&mut pres, &part, |xml| {
        let at = xml.rfind("Sheet1!$A$2:$A$4").unwrap();
        format!(
            "{}Sheet1!$F$2:$F$4{}",
            &xml[..at],
            &xml[at + "Sheet1!$A$2:$A$4".len()..]
        )
    });
    let c = chart(&mut pres, 0, shape);
    assert!(c.data.is_none(), "{:?}", c.data);
    let err = refused(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![cell("B2", ChartCellValue::Number { value: 1.0 })],
            ranges: None,
        }],
    );
    assert!(err.contains("different categories"), "{err}");
}

#[test]
fn set_chart_cells_refreshes_multi_level_category_labels() {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    let book = workbook_of(&mut pres, &part);
    // Column A: the outer level, B: the inner labels, C: the values.
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let mut inner = Package::open(pres.pkg.read(&book).unwrap().into_owned()).unwrap();
    inner.write(
        "/xl/worksheets/sheet1.xml",
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><worksheet xmlns=\"{main}\"><sheetData><row r=\"1\"><c r=\"C1\" t=\"inlineStr\"><is><t>S</t></is></c></row><row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>H1</t></is></c><c r=\"B2\" t=\"inlineStr\"><is><t>Jan</t></is></c><c r=\"C2\"><v>1</v></c></row><row r=\"3\"><c r=\"B3\" t=\"inlineStr\"><is><t>Feb</t></is></c><c r=\"C3\"><v>2</v></c></row><row r=\"4\"><c r=\"A4\" t=\"inlineStr\"><is><t>H2</t></is></c><c r=\"B4\" t=\"inlineStr\"><is><t>Mar</t></is></c><c r=\"C4\"><v>3</v></c></row></sheetData></worksheet>").into_bytes(),
        None,
    );
    pres.pkg.write(&book, inner.save().unwrap(), None);
    let series = "<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:strRef><c:f>Sheet1!$C$1</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>S</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat><c:multiLvlStrRef><c:f>Sheet1!$A$2:$B$4</c:f><c:multiLvlStrCache><c:ptCount val=\"3\"/><c:lvl><c:pt idx=\"0\"><c:v>Jan</c:v></c:pt><c:pt idx=\"1\"><c:v>Feb</c:v></c:pt><c:pt idx=\"2\"><c:v>Mar</c:v></c:pt></c:lvl><c:lvl><c:pt idx=\"0\"><c:v>H1</c:v></c:pt><c:pt idx=\"2\"><c:v>H2</c:v></c:pt></c:lvl></c:multiLvlStrCache></c:multiLvlStrRef></c:cat><c:val><c:numRef><c:f>Sheet1!$C$2:$C$4</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"3\"/><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>2</c:v></c:pt><c:pt idx=\"2\"><c:v>3</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>";
    edit_chart_xml(&mut pres, &part, |xml| {
        let start = xml.find("<c:ser>").unwrap();
        let end = xml.rfind("</c:ser>").unwrap() + "</c:ser>".len();
        format!("{}{series}{}", &xml[..start], &xml[end..])
    });
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![cell("B3", ChartCellValue::Text { text: "Apr".into() })],
            ranges: None,
        }],
    );
    let xml = text_of(&pres, &part);
    assert!(xml.contains("<c:v>Apr</c:v>"), "{xml}");
    assert!(!xml.contains("<c:v>Feb</c:v>"), "{xml}");
    assert!(
        xml.contains("<c:pt idx=\"2\"><c:v>H2</c:v></c:pt>"),
        "{xml}"
    );
    assert!(xml.contains("<c:f>Sheet1!$A$2:$B$4</c:f>"), "{xml}");
    assert_integrity(&mut pres);
}

#[test]
fn chart_edits_keep_shared_formulas_whole() {
    let (mut pres, shape, _, book) = rows_chart();
    edit_sheet_xml(&mut pres, &book, |xml| {
        xml.replace(
            "<f>6.288-C2</f>",
            "<f t=\"shared\" ref=\"C3:E3\" si=\"0\">6.288-C2</f>",
        )
        .replace("<f>7.356-D2</f>", "<f t=\"shared\" si=\"0\"/>")
    });
    let err = refused(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![cell("C3", ChartCellValue::Number { value: 1.0 })],
            ranges: None,
        }],
    );
    assert!(
        err.contains("C3 holds a formula other cells share"),
        "{err}"
    );
    // Its followers are free to change.
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![cell("D3", ChartCellValue::Number { value: 1.0 })],
            ranges: None,
        }],
    );
}

#[test]
fn growing_a_headerless_table_leaves_its_first_row_alone() {
    let (mut pres, shape, _, book) = chart_with_table(
        r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Table1" displayName="Table1" ref="A1:C4" headerRowCount="0" totalsRowShown="0"><tableColumns count="3"><tableColumn id="1" name="Column1"/><tableColumn id="2" name="Column2"/><tableColumn id="3" name="Column3"/></tableColumns></table>"#,
    );
    let before = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    let c = chart(&mut pres, 0, shape);
    let (categories, mut series) = shown(&c);
    series.push(data("2026", &[Some(1.0), Some(2.0), Some(3.0)]));
    apply(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories,
            series,
        }],
    );
    let table = workbook_text(&pres, &book, "/xl/tables/table1.xml");
    assert!(table.contains("ref=\"A1:D4\""), "{table}");
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    // The first row is data: a blank A1 stays blank, not "Category".
    let a1 = |xml: &str| {
        let start = xml.find("<c r=\"A1\"");
        start.map(|s| {
            let rest = &xml[s..];
            let end = rest
                .find("</c>")
                .map(|e| e + 4)
                .into_iter()
                .chain(rest.find("/>").map(|e| e + 2))
                .min()
                .unwrap();
            rest[..end].to_owned()
        })
    };
    assert_eq!(a1(&before), a1(&sheet), "{sheet}");
    assert!(!sheet.contains(">Category<"), "{sheet}");
}

#[test]
fn a_shared_formulas_master_takes_a_new_result() {
    let (mut pres, shape, _, book) = rows_chart();
    edit_sheet_xml(&mut pres, &book, |xml| {
        xml.replace(
            "<f>6.288-C2</f>",
            "<f t=\"shared\" ref=\"C3:E3\" si=\"0\">6.288-C2</f>",
        )
        .replace("<f>7.356-D2</f>", "<f t=\"shared\" si=\"0\"/>")
    });
    // C2 changed, so C3 (the master) recalculated: same expression.
    apply(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![
                cell("C2", ChartCellValue::Number { value: 1.0 }),
                cell(
                    "C3",
                    ChartCellValue::Formula {
                        formula: "6.288-C2".into(),
                        result: ChartCellResult::Number { value: 5.288 },
                    },
                ),
            ],
            ranges: None,
        }],
    );
    let sheet = workbook_text(&pres, &book, "/xl/worksheets/sheet1.xml");
    assert!(
        sheet.contains("<f t=\"shared\" ref=\"C3:E3\" si=\"0\">6.288-C2</f><v>5.288</v>"),
        "{sheet}"
    );
    assert_eq!(chart(&mut pres, 0, shape).series[1].values[1], Some(5.288));
}

#[test]
fn chart_edits_refuse_roles_a_series_cannot_have() {
    let (mut pres, shape, _, _) = rows_chart();
    let mut with_x = range(Some("A2"), "B2:E2");
    with_x.x = Some("B4:E4".into());
    let err = refused(
        &mut pres,
        vec![EditOp::SetChartCells {
            slide: 256,
            shape,
            cells: vec![],
            ranges: Some(ChartDataRanges {
                categories: Some("B1:E1".into()),
                series: vec![with_x],
            }),
        }],
    );
    assert!(err.contains("only scatter and bubble"), "{err}");

    // Series of a scatter chart that share x cells write them once.
    let mut pres = corpus("charts-advanced.pptx");
    let (i, _, shape, _) = find_chart(&mut pres, |c| c.kind.name() == "scatter");
    let part = chart_part_of(&mut pres, i, shape);
    edit_chart_xml(&mut pres, &part, |xml| {
        xml.replace("Sheet1!$A$9:$A$13", "Sheet1!$A$2:$A$6")
    });
    let mut pres = assert_integrity(&mut pres);
    let slide = slide_id(&pres, i);
    let scatter = chart(&mut pres, i, shape);
    let (categories, mut series) = shown_xy(&scatter);
    if let Some(x) = series[0].x.as_mut() {
        x[0] = Some(100.0);
    }
    let err = refused(
        &mut pres,
        vec![EditOp::SetChartData {
            slide,
            shape,
            categories,
            series,
        }],
    );
    assert!(err.contains("share x values"), "{err}");
}

#[test]
fn a_charts_own_data_takes_no_plots_x_values_or_sizes() {
    let mut pres = Presentation::open(deck(&[""])).unwrap();
    let r = apply(&mut pres, vec![new_chart("column", None)]);
    let shape = r.created[0].shape.unwrap();
    let part = chart_part_of(&mut pres, 0, shape);
    edit_chart_xml(&mut pres, &part, |xml| {
        let mut out = String::new();
        let mut rest = xml.as_str();
        while let Some(start) = rest.find("<c:val>") {
            let end = start + rest[start..].find("</c:val>").unwrap() + "</c:val>".len();
            out.push_str(&rest[..start]);
            out.push_str("<c:val><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val=\"3\"/><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>2</c:v></c:pt><c:pt idx=\"2\"><c:v>3</c:v></c:pt></c:numLit></c:val>");
            rest = &rest[end..];
        }
        out.push_str(rest);
        out
    });
    let c = chart(&mut pres, 0, shape);
    let (categories, mut series) = shown(&c);
    series[1].plot = Some(7);
    let err = refused(
        &mut pres,
        vec![EditOp::SetChartData {
            slide: 256,
            shape,
            categories,
            series,
        }],
    );
    assert!(err.contains("series 1 has a plot"), "{err}");
}
