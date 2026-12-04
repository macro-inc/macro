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
