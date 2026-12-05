use super::*;

fn at(col: u32, row: u32) -> CellRef {
    CellRef { col, row }
}

#[test]
fn chart_formulas_parse_to_ranges() {
    let r = parse_range("Sheet1!$B$2:$L$2").unwrap();
    assert_eq!(r.sheet, "Sheet1");
    assert_eq!(r.sheet_written, "Sheet1");
    assert_eq!((r.start, r.end), (at(1, 2), at(11, 2)));
    assert_eq!(r.line().unwrap().len(), 11);

    let r = parse_range("'It''s data'!A1").unwrap();
    assert_eq!(r.sheet, "It's data");
    assert_eq!(r.sheet_written, "'It''s data'");
    assert_eq!((r.start, r.end), (at(0, 1), at(0, 1)));

    let r = parse_range("Data!$C$9:$A$2").unwrap();
    assert_eq!((r.start, r.end), (at(0, 2), at(2, 9)), "corners normalize");
    assert!(r.line().is_none(), "a block is not a line");

    for bad in [
        "$A$1",
        "[1]Sheet1!$A$1",
        "(Sheet1!$A$1,Sheet1!$C$1)",
        "Sheet1!$A$1:",
        "'open!$A$1",
        "Sheet1!$XFE$1",
        "Sheet1!$A$0",
        "Name",
    ] {
        assert_eq!(parse_range(bad), None, "{bad}");
    }
}

#[test]
fn formulas_write_single_cells_and_lines() {
    assert_eq!(formula("Sheet1", &[at(0, 2)]).unwrap(), "Sheet1!$A$2");
    assert_eq!(
        formula("'My sheet'", &[at(1, 1), at(2, 1), at(27, 1)]).unwrap(),
        "'My sheet'!$B$1:$AB$1"
    );
    assert_eq!(formula("S", &[]), None);
}

#[test]
fn built_in_formats_cover_accounting() {
    assert_eq!(builtin_format(0), Some("General"));
    assert_eq!(
        builtin_format(43),
        Some(r#"_(* #,##0.00_);_(* \(#,##0.00\);_(* "-"??_);_(@_)"#)
    );
    assert_eq!(builtin_format(100), None);
}

/// A workbook whose Sheet1 holds `sheet_data` (inner `sheetData` XML).
fn workbook(sheet_data: &str) -> Vec<u8> {
    let bytes = super::super::chart_workbook::create(&super::super::chart_workbook::SheetData {
        categories: &["A".to_owned()],
        numeric_categories: false,
        series: &[],
    })
    .unwrap();
    let mut pkg = Package::open(bytes).unwrap();
    pkg.write(
        "/xl/worksheets/sheet1.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{sheet_data}</sheetData></worksheet>"
        )
        .into_bytes(),
        None,
    );
    pkg.save().unwrap()
}

fn sheet_xml(bytes: Vec<u8>) -> String {
    let pkg = Package::open(bytes).unwrap();
    String::from_utf8(pkg.read("/xl/worksheets/sheet1.xml").unwrap().into_owned()).unwrap()
}

#[test]
fn clearing_a_cell_keeps_the_addresses_after_it() {
    // C2 and D2 have no `r`: their addresses follow from their positions.
    let bytes =
        workbook("<row r=\"2\"><c r=\"B2\"><v>1</v></c><c><v>2</v></c><c><v>3</v></c></row>");
    let mut sheet = Sheet::open(&bytes, "Sheet1").unwrap();
    assert_eq!(sheet.value(at(3, 2)), CellValue::Number(3.0));
    sheet.set_number(at(2, 2), None).unwrap();
    let xml = sheet_xml(sheet.save().unwrap());
    assert!(xml.contains("<c r=\"D2\"><v>3</v></c>"), "{xml}");
    assert!(!xml.contains("<v>2</v>"), "{xml}");
}

#[test]
fn a_formula_without_a_result_is_not_free() {
    let bytes = workbook("<row r=\"5\"><c r=\"A5\"><f>1+1</f></c><c r=\"B5\" s=\"1\"/></row>");
    let sheet = Sheet::open(&bytes, "Sheet1").unwrap();
    assert_eq!(sheet.value(at(0, 5)), CellValue::Empty, "no cached result");
    assert!(sheet.occupied(at(0, 5)), "but a formula");
    assert!(!sheet.occupied(at(1, 5)), "a styled blank is free");
    assert!(!sheet.occupied(at(2, 5)), "an absent cell is free");
}
