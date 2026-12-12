use super::*;

#[test]
fn sheet_id_validation_and_numeric_helper() {
    let numeric = SheetId::parse("42").expect("valid");
    assert_eq!(numeric.ooxml_numeric_id(), Some(42));

    let zero_padded = SheetId::parse("01").expect("valid id");
    assert_eq!(zero_padded.ooxml_numeric_id(), None);

    let named = SheetId::parse("sheet_custom-1").expect("valid");
    assert_eq!(named.ooxml_numeric_id(), None);

    assert!(SheetId::parse("").is_err());
    assert!(SheetId::parse("bad/path").is_err());
    assert!(SheetId::parse("bad\\path").is_err());
    assert!(SheetId::parse("has space").is_err());
    assert!(SheetId::parse(&"a".repeat(129)).is_err());
}

#[test]
fn sheet_name_excel_validation() {
    let ok = SheetName::parse("Q1 Revenue (2026)").expect("valid");
    let same_case = SheetName::parse("q1 revenue (2026)").expect("valid");
    assert!(ok.eq_excel(&same_case));

    // Exact 31 Unicode chars allowed.
    let exact_31 = "é".repeat(31);
    assert!(SheetName::parse(&exact_31).is_ok());
    assert!(SheetName::parse(&"é".repeat(32)).is_err());

    // Internal single quote allowed; leading/trailing single quote forbidden.
    assert!(SheetName::parse("Q1'26").is_ok());
    assert!(SheetName::parse("'Leading").is_err());
    assert!(SheetName::parse("Trailing'").is_err());

    // Empty, whitespace-only, forbidden punctuation, and control characters rejected.
    for bad in [
        "",
        "   ",
        "A:B",
        "A\\B",
        "A/B",
        "A?B",
        "A*B",
        "A[B",
        "A]B",
        "Line\nBreak",
        "Tab\tName",
    ] {
        assert!(SheetName::parse(bad).is_err(), "expected error for `{bad}`");
    }
}

#[test]
fn cell_ref_parsing_formatting_and_ordering() {
    let a1 = CellRef::parse("a1").expect("valid");
    assert_eq!(a1.col(), 1);
    assert_eq!(a1.row(), 1);
    assert_eq!(a1.to_a1(), "A1");

    let z1 = CellRef::parse("Z1").expect("valid");
    assert_eq!(z1.col(), 26);
    assert_eq!(z1.to_a1(), "Z1");

    let aa1 = CellRef::parse("AA1").expect("valid");
    assert_eq!(aa1.col(), 27);
    assert_eq!(aa1.to_a1(), "AA1");

    let max = CellRef::parse("XFD1048576").expect("valid max Excel cell");
    assert_eq!(max.col(), MAX_EXCEL_COL);
    assert_eq!(max.row(), MAX_EXCEL_ROW);
    assert_eq!(max.to_a1(), "XFD1048576");

    // Ordering is strictly by (row, col).
    let b1 = CellRef::parse("B1").expect("valid");
    let a2 = CellRef::parse("A2").expect("valid");
    assert!(a1 < b1);
    assert!(b1 < a2);
    assert!(a2 < max);

    // Out-of-bounds and malformed refs rejected.
    for bad in [
        "", "A0", "A01", "A1048577", "XFE1", "AAAA1", "1A", "$A$1", "A", "12",
    ] {
        assert!(CellRef::parse(bad).is_err(), "expected error for `{bad}`");
    }
}

#[test]
fn cell_value_normalization_rejects_non_finite_and_strips_leading_equals() {
    assert_eq!(
        CellValue::Number(-0.0).normalize(),
        Ok(CellValue::Number(0.0))
    );
    assert!(CellValue::Number(f64::NAN).normalize().is_err());
    assert!(CellValue::Number(f64::INFINITY).normalize().is_err());
    assert!(CellValue::Number(f64::NEG_INFINITY).normalize().is_err());

    let formula = CellValue::Formula {
        expression: "=SUM(A1:A5)".to_owned(),
        cached: Some(Box::new(CachedValue::Number(-0.0))),
    };
    assert_eq!(
        formula.normalize(),
        Ok(CellValue::Formula {
            expression: "SUM(A1:A5)".to_owned(),
            cached: Some(Box::new(CachedValue::Number(0.0))),
        })
    );

    let bad_formula = CellValue::Formula {
        expression: "1/0".to_owned(),
        cached: Some(Box::new(CachedValue::Number(f64::NAN))),
    };
    assert!(bad_formula.normalize().is_err());
}
