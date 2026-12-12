use std::collections::BTreeMap;

use opc_core::RelId;

use super::*;
use crate::schema::{StoredCell, WorkbookSheetEntry};
use crate::types::{CachedValue, CellRef, CellValue, SheetName};

#[test]
fn shared_strings_handles_plain_rich_text_entities_whitespace_and_skips_phonetics() {
    let xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="4" uniqueCount="4">"#,
        r#"<si><t>Plain &amp; Simple</t></si>"#,
        r#"<si><r><rPr><b/></rPr><t xml:space="preserve">Bold </t></r><r><t>Text</t></r><rPh sb="0" eb="4"><t>IGNORED</t></rPh></si>"#,
        r#"<si/>"#,
        r#"<si><t xml:space="preserve">  spaced  </t></si>"#,
        r#"</sst>"#
    );

    let parsed = parse_shared_strings(xml, "/xl/sharedStrings.xml").expect("valid sst");
    assert_eq!(
        parsed,
        vec!["Plain & Simple", "Bold Text", "", "  spaced  "]
    );
}

#[test]
fn workbook_parser_respects_mc_alternate_content_and_strict_namespaces() {
    let xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://purl.oclc.org/ooxml/spreadsheetml/main" "#,
        r#"xmlns:r="http://purl.oclc.org/ooxml/officeDocument/relationships" "#,
        r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">"#,
        r#"<sheets>"#,
        r#"<sheet name="Strict1" sheetId="1" r:id="rId1"/>"#,
        r#"<mc:AlternateContent>"#,
        r#"<mc:Choice Requires="x14"><sheet name="Choice1" sheetId="2" r:id="rId2"/></mc:Choice>"#,
        r#"<mc:Choice Requires="x15"><sheet name="Choice2Ignored" sheetId="9" r:id="rId9"/></mc:Choice>"#,
        r#"<mc:Fallback><sheet name="FallbackIgnored" sheetId="10" r:id="rId10"/></mc:Fallback>"#,
        r#"</mc:AlternateContent>"#,
        r#"</sheets>"#,
        r#"</workbook>"#
    );

    let parsed = parse_workbook_sheets(xml, "/xl/workbook.xml").expect("valid strict workbook");
    assert!(parsed.strict_ooxml);
    assert_eq!(parsed.sheets.len(), 2);
    assert_eq!(parsed.sheets[0].name.as_str(), "Strict1");
    assert_eq!(parsed.sheets[1].name.as_str(), "Choice1");
}

#[test]
fn workbook_rewriter_preserves_surrounding_bytes_and_prefixes() {
    let raw = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<x:workbook xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:rel="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<x:bookViews><x:workbookView activeTab="0"/></x:bookViews>"#,
        r#"<x:sheets><x:sheet name="Old" sheetId="1" rel:id="rId1"/></x:sheets>"#,
        r#"<x:calcPr calcId="123456"/>"#,
        r#"</x:workbook>"#
    );

    let entries = vec![
        WorkbookSheetEntry {
            ooxml_id: 1,
            name: SheetName::parse("Renamed").expect("valid"),
            state: None,
            rel_id: RelId::parse("rId1").expect("valid"),
        },
        WorkbookSheetEntry {
            ooxml_id: 2,
            name: SheetName::parse("HiddenTab").expect("valid"),
            state: Some("hidden".to_owned()),
            rel_id: RelId::parse("rId2").expect("valid"),
        },
    ];

    let rewritten = rewrite_workbook_sheets(raw, &entries, "/xl/workbook.xml").expect("rewrite");
    assert!(rewritten.contains(r#"<x:bookViews><x:workbookView activeTab="0"/></x:bookViews>"#));
    assert!(rewritten.contains(r#"<x:calcPr calcId="123456"/>"#));
    assert!(rewritten.contains(r#"<x:sheet name="Renamed" sheetId="1" rel:id="rId1"/>"#));
    assert!(
        rewritten
            .contains(r#"<x:sheet name="HiddenTab" sheetId="2" state="hidden" rel:id="rId2"/>"#)
    );
}

#[test]
fn worksheet_parser_and_rewriter_handle_all_cell_types_and_preserve_untouched_xml() {
    let shared_strings = vec!["Shared Hello".to_owned()];
    let raw_ws = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<dimension ref="A1:F1"/>"#,
        r#"<sheetViews><sheetView tabSelected="1" workbookViewId="0"/></sheetViews>"#,
        r#"<sheetData>"#,
        r#"<row r="1" ht="22" customHeight="1">"#,
        r#"<c r="A1" t="s" s="3"><v>0</v></c>"#,
        r#"<c r="B1" s="4"><v>12.5</v></c>"#,
        r#"<c r="C1" t="b"><v>1</v></c>"#,
        r#"<c r="D1" t="e"><v>#DIV/0!</v></c>"#,
        r#"<c r="E1" t="inlineStr"><is><t>Inline</t></is></c>"#,
        r#"<c r="F1"><f>B1*2</f><v>25</v></c>"#,
        r#"</row>"#,
        r#"</sheetData>"#,
        r#"<mergeCells count="1"><mergeCell ref="A3:B3"/></mergeCells>"#,
        r#"</worksheet>"#
    );

    let parsed =
        parse_worksheet_cells(raw_ws, &shared_strings, "/xl/worksheets/sheet1.xml").expect("parse");
    assert!(parsed.is_worksheet);
    assert_eq!(parsed.cells.len(), 6);
    assert_eq!(
        parsed.cells[&CellRef::parse("A1").expect("ref")].value,
        CellValue::Text("Shared Hello".to_owned())
    );
    assert_eq!(
        parsed.cells[&CellRef::parse("B1").expect("ref")].value,
        CellValue::Number(12.5)
    );
    assert_eq!(
        parsed.cells[&CellRef::parse("C1").expect("ref")].value,
        CellValue::Bool(true)
    );
    assert_eq!(
        parsed.cells[&CellRef::parse("D1").expect("ref")].value,
        CellValue::Error("#DIV/0!".to_owned())
    );
    assert_eq!(
        parsed.cells[&CellRef::parse("E1").expect("ref")].value,
        CellValue::Text("Inline".to_owned())
    );
    assert_eq!(
        parsed.cells[&CellRef::parse("F1").expect("ref")].value,
        CellValue::Formula {
            expression: "B1*2".to_owned(),
            cached: Some(Box::new(CachedValue::Number(25.0))),
        }
    );

    // Edit only B1 and add C3, preserving A1 verbatim and stripping illegal XML 1.0 control chars.
    let mut current: BTreeMap<CellRef, StoredCell> = parsed
        .cells
        .into_iter()
        .map(|(k, v)| {
            (
                k,
                StoredCell {
                    value: v.value,
                    style_idx: v.style_idx,
                },
            )
        })
        .collect();
    current.insert(
        CellRef::parse("B1").expect("ref"),
        StoredCell {
            value: CellValue::Text("  edited\u{0000}\u{0007}  ".to_owned()),
            style_idx: Some(4),
        },
    );
    current.insert(
        CellRef::parse("C3").expect("ref"),
        StoredCell {
            value: CellValue::Number(99.0),
            style_idx: None,
        },
    );

    let rewritten = rewrite_worksheet_xml(
        raw_ws,
        &shared_strings,
        &current,
        "/xl/worksheets/sheet1.xml",
    )
    .expect("rewrite");

    // Untouched A1 keeps original t="s" shared-string XML verbatim.
    assert!(rewritten.contains(r#"<c r="A1" t="s" s="3"><v>0</v></c>"#));
    // Edited B1 preserves style s="4", uses inlineStr + xml:space="preserve", strips NUL/BEL.
    assert!(rewritten.contains(
        r#"<c r="B1" s="4" t="inlineStr"><is><t xml:space="preserve">  edited  </t></is></c>"#
    ));
    // Dimension expanded to A1:F3 and surrounding <sheetViews>/<mergeCells> preserved verbatim.
    assert!(rewritten.contains(r#"<dimension ref="A1:F3"/>"#));
    assert!(rewritten.contains(r#"<row r="1" ht="22" customHeight="1">"#));
    assert!(rewritten.contains(r#"<mergeCells count="1"><mergeCell ref="A3:B3"/></mergeCells>"#));
}

#[test]
fn implicit_r_cells_inject_explicit_r_so_clearing_b1_preserves_c1_column() {
    let raw_ws = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c><v>10</v></c><c><v>20</v></c><c><v>30</v></c><c s="2"/></row>"#,
        r#"</sheetData></worksheet>"#
    );

    let parsed = parse_worksheet_cells(raw_ws, &[], "/xl/worksheets/sheet1.xml").expect("parse");
    let mut current: BTreeMap<CellRef, StoredCell> = parsed
        .cells
        .into_iter()
        .map(|(k, v)| {
            (
                k,
                StoredCell {
                    value: v.value,
                    style_idx: v.style_idx,
                },
            )
        })
        .collect();
    // Clear B1; C1 must remain at C1 (not shift to B1) and D1 styled empty must stay at D1.
    current.remove(&CellRef::parse("B1").expect("ref"));

    let rewritten =
        rewrite_worksheet_xml(raw_ws, &[], &current, "/xl/worksheets/sheet1.xml").expect("rewrite");
    assert!(rewritten.contains(r#"<c r="C1"><v>30</v></c>"#));
    assert!(rewritten.contains(r#"<c r="D1" s="2"/>"#));

    let reparsed =
        parse_worksheet_cells(&rewritten, &[], "/xl/worksheets/sheet1.xml").expect("reparse");
    assert_eq!(
        reparsed
            .cells
            .get(&CellRef::parse("A1").expect("ref"))
            .map(|c| &c.value),
        Some(&CellValue::Number(10.0))
    );
    assert!(
        !reparsed
            .cells
            .contains_key(&CellRef::parse("B1").expect("ref"))
    );
    assert_eq!(
        reparsed
            .cells
            .get(&CellRef::parse("C1").expect("ref"))
            .map(|c| &c.value),
        Some(&CellValue::Number(30.0))
    );
}

#[test]
fn broken_shared_formula_preserves_edited_slave_and_never_emits_empty_formula() {
    let raw_ws = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<dimension ref="A1:A5"/>"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1"><f t="shared" ref="A1:A5" si="0">B1*2</f><v>10</v></c></row>"#,
        r#"<row r="2"><c r="A2"><f t="shared" si="0"/><v>20</v></c></row>"#,
        r#"<row r="3"><c r="A3"><f t="shared" si="0"/><v>30</v></c></row>"#,
        r#"<row r="4"><c r="A4"><f t="shared" si="0"/></c></row>"#,
        r#"<row r="5"><c r="A5" s="7"><f t="shared" si="0"/></c></row>"#,
        r#"</sheetData></worksheet>"#
    );

    let parsed = parse_worksheet_cells(raw_ws, &[], "/xl/worksheets/sheet1.xml").expect("parse");
    let mut current: BTreeMap<CellRef, StoredCell> = parsed
        .cells
        .into_iter()
        .map(|(k, v)| {
            (
                k,
                StoredCell {
                    value: v.value,
                    style_idx: v.style_idx,
                },
            )
        })
        .collect();

    // Edit master A1 (breaks shared si=0) AND edit former slave A2 to a brand new formula.
    current.insert(
        CellRef::parse("A1").expect("ref"),
        StoredCell {
            value: CellValue::Number(99.0),
            style_idx: None,
        },
    );
    current.insert(
        CellRef::parse("A2").expect("ref"),
        StoredCell {
            value: CellValue::Formula {
                expression: "B2*3".to_owned(),
                cached: Some(Box::new(CachedValue::Number(30.0))),
            },
            style_idx: None,
        },
    );

    let rewritten =
        rewrite_worksheet_xml(raw_ws, &[], &current, "/xl/worksheets/sheet1.xml").expect("rewrite");

    // Edited former slave A2 preserves its new formula!
    assert!(rewritten.contains(r#"<c r="A2"><f>B2*3</f><v>30</v></c>"#));
    // Untouched cached slave A3 degrades to cached numeric value.
    assert!(rewritten.contains(r#"<c r="A3"><v>30</v></c>"#));
    // Untouched uncached unstyled slave A4 is omitted (never emits invalid <f></f>).
    assert!(!rewritten.contains(r#"r="A4""#));
    assert!(!rewritten.contains("<f></f>"));
    // Untouched uncached styled slave A5 degrades to styled empty cell <c r="A5" s="7"/>.
    assert!(rewritten.contains(r#"<c r="A5" s="7"/>"#));
}

#[test]
fn self_closing_v_preserves_empty_string_value_and_cached_formula_string() {
    let raw_ws = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1">"#,
        r#"<c r="A1" t="str"><f>IF(B1=0,"","x")</f><v/></c>"#,
        r#"<c r="A2" t="str"><v/></c>"#,
        r#"</row></sheetData></worksheet>"#
    );

    let parsed = parse_worksheet_cells(raw_ws, &[], "/xl/worksheets/sheet1.xml").expect("parse");
    assert_eq!(
        parsed
            .cells
            .get(&CellRef::parse("A1").expect("ref"))
            .map(|c| &c.value),
        Some(&CellValue::Formula {
            expression: r#"IF(B1=0,"","x")"#.to_owned(),
            cached: Some(Box::new(CachedValue::Text(String::new()))),
        })
    );
    assert_eq!(
        parsed
            .cells
            .get(&CellRef::parse("A2").expect("ref"))
            .map(|c| &c.value),
        Some(&CellValue::Text(String::new()))
    );
}

#[test]
fn clearing_all_cells_in_styled_row_preserves_row_attributes_and_dimension_xmlns() {
    let raw_ws = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<x:dimension xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" ref="A1:A2"/>"#,
        r#"<sheetData>"#,
        r#"<row r="1" ht="24" customHeight="1" hidden="1"><c r="A1"><v>10</v></c></row>"#,
        r#"<row r="2"><c r="A2"><v>20</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );

    let current: BTreeMap<CellRef, StoredCell> = BTreeMap::new();
    let rewritten =
        rewrite_worksheet_xml(raw_ws, &[], &current, "/xl/worksheets/sheet1.xml").expect("rewrite");

    // Styled/hidden row 1 survives as self-closing <row .../>; plain row 2 is omitted.
    assert!(rewritten.contains(r#"<row r="1" ht="24" customHeight="1" hidden="1"/>"#));
    assert!(!rewritten.contains(r#"<row r="2""#));
    // Local xmlns on <x:dimension> is preserved!
    assert!(rewritten.contains(
        r#"<x:dimension xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" ref="A1"/>"#
    ));
}

#[test]
fn workbook_rewriter_avoids_duplicate_xmlns_r_when_locally_bound_to_other_ns() {
    let raw = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheets xmlns:r="http://example.com/non-rel">"#,
        r#"<sheet xmlns:rel="http://schemas.openxmlformats.org/officeDocument/2006/relationships" name="S1" sheetId="1" rel:id="rId1"/>"#,
        r#"</sheets></workbook>"#
    );

    let entries = vec![WorkbookSheetEntry {
        ooxml_id: 1,
        name: SheetName::parse("Renamed").expect("valid"),
        state: None,
        rel_id: RelId::parse("rId1").expect("valid"),
    }];

    let rewritten = rewrite_workbook_sheets(raw, &entries, "/xl/workbook.xml").expect("rewrite");
    assert_eq!(rewritten.matches("xmlns:r=").count(), 1);
    assert!(rewritten.contains(
        r#"xmlns:r_rel1="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#
    ));
    let reparsed = parse_workbook_sheets(&rewritten, "/xl/workbook.xml").expect("valid xml");
    assert_eq!(reparsed.sheets.len(), 1);
    assert_eq!(reparsed.sheets[0].name.as_str(), "Renamed");
    assert_eq!(reparsed.sheets[0].rel_id.as_str(), "rId1");
}
