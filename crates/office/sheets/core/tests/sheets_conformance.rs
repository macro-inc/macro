//! Standardized conformance, real-world corpus, fault-injection, and property-based CRDT
//! convergence tests for [`sheets_core::SheetsEngine`] via [`office_conformance`].

use std::path::PathBuf;

use loro::{ExportMode, LoroDoc, LoroValue};
use office_conformance::{
    CorpusEntry, FakeAssetStore, NoopScorecardHook, VisualDiffHook, VisualDiffScore,
    check_package_invariants, diff_packages, run_corpus, verify_crdt_convergence,
    verify_multi_peer_convergence, verify_noop_roundtrip, verify_surgical_edit,
};
use opc_core::{
    AssetError, ContentType, OfficeEngine, OpcError, OpcPackage, PartPath, RelSource, RelType,
    Relationships,
};
use proptest::prelude::*;
use sheets_core::{
    CALC_CHAIN_CONTENT_TYPE, CALC_CHAIN_REL_TYPE, CachedValue, CellRef, CellValue,
    SHARED_STRINGS_REL_TYPE, STYLES_REL_TYPE, SheetEditOp, SheetId, SheetName, SheetsEngine,
    SheetsError, WORKBOOK_CONTENT_TYPE, WORKSHEET_CONTENT_TYPE, WORKSHEET_REL_TYPE,
    WORKSHEET_REL_TYPE_STRICT,
};

const SHARED_STRINGS_CT: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml";
const STYLES_CT: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml";
const DRAWING_CT: &str = "application/vnd.openxmlformats-officedocument.drawing+xml";
const PRINTER_SETTINGS_CT: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.printerSettings";

const DRAWING_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const PRINTER_SETTINGS_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/printerSettings";
const OFFICE_DOC_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const OFFICE_DOC_REL_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument";

/// Builds a rich multi-sheet synthetic `.xlsx` with 3 sheets, shared strings (including
/// rich text and `<rPh>` phonetic runs), styles, `calcChain.xml`, a drawing + embedded PNG,
/// a binary `printerSettings1.bin`, formulas, booleans, errors, empty styled cells, and `<mergeCells>`.
fn synthetic_workbook_xlsx() -> Vec<u8> {
    let mut pkg = OpcPackage::new();

    let wb_path = PartPath::parse("/xl/workbook.xml").expect("valid");
    let s1_path = PartPath::parse("/xl/worksheets/sheet1.xml").expect("valid");
    let s2_path = PartPath::parse("/xl/worksheets/sheet2.xml").expect("valid");
    let s3_path = PartPath::parse("/xl/worksheets/sheet3.xml").expect("valid");
    let sst_path = PartPath::parse("/xl/sharedStrings.xml").expect("valid");
    let styles_path = PartPath::parse("/xl/styles.xml").expect("valid");
    let calc_path = PartPath::parse("/xl/calcChain.xml").expect("valid");
    let drawing_path = PartPath::parse("/xl/drawings/drawing1.xml").expect("valid");
    let image_path = PartPath::parse("/xl/media/image1.png").expect("valid");
    let printer_path = PartPath::parse("/xl/printerSettings/printerSettings1.bin").expect("valid");

    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("valid"))
        .expect("valid");
    pkg.content_types_mut()
        .ensure_default(
            "bin",
            ContentType::parse(PRINTER_SETTINGS_CT).expect("valid"),
        )
        .expect("valid");

    let wb_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<bookViews><workbookView xWindow="0" yWindow="0" windowWidth="20000" windowHeight="12000"/></bookViews>"#,
        r#"<sheets>"#,
        r#"<sheet name="Summary" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Details" sheetId="2" r:id="rId2"/>"#,
        r#"<sheet name="Assumptions" sheetId="3" state="hidden" r:id="rId3"/>"#,
        r#"</sheets>"#,
        r#"<calcPr calcId="191029"/>"#,
        r#"</workbook>"#
    );

    let s1_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<dimension ref="A1:D3"/>"#,
        r#"<sheetViews><sheetView tabSelected="1" workbookViewId="0"/></sheetViews>"#,
        r#"<sheetFormatPr defaultRowHeight="15"/>"#,
        r#"<sheetData>"#,
        r#"<row r="1" ht="20" customHeight="1">"#,
        r#"<c r="A1" t="s" s="1"><v>0</v></c>"#,
        r#"<c r="B1" t="s" s="1"><v>1</v></c>"#,
        r#"<c r="C1" t="b"><v>1</v></c>"#,
        r#"<c r="D1" t="e"><v>#DIV/0!</v></c>"#,
        r#"</row>"#,
        r#"<row r="2">"#,
        r#"<c r="A2" t="inlineStr"><is><t>Revenue</t></is></c>"#,
        r#"<c r="B2" s="2"><v>1000.5</v></c>"#,
        r#"<c r="C2" s="3"><f>B2*2</f><v>2001</v></c>"#,
        r#"<c r="D2" s="4"/>"#,
        r#"</row>"#,
        r#"<row r="3"><c r="A3" t="s"><v>2</v></c></row>"#,
        r#"</sheetData>"#,
        r#"<mergeCells count="1"><mergeCell ref="A3:B3"/></mergeCells>"#,
        r#"<drawing r:id="rId1"/>"#,
        r#"<pageSetup r:id="rId2"/>"#,
        r#"</worksheet>"#
    );

    let s2_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<dimension ref="A1:B2"/>"#,
        r#"<sheetData>"#,
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1"><v>42</v></c></row>"#,
        r#"<row r="2"><c r="A2" t="str"><f>A1&amp;"!"</f><v>Metric!</v></c><c r="B2" t="b"><v>0</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );

    let s3_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<dimension ref="A1"/>"#,
        r#"<sheetData><row r="1"><c r="A1"><v>0.08</v></c></row></sheetData></worksheet>"#
    );

    let sst_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="3" uniqueCount="3">"#,
        r#"<si><t>Metric</t></si>"#,
        r#"<si><r><rPr><b/></rPr><t xml:space="preserve">FY </t></r><r><t>2026</t></r><rPh sb="0" eb="2"><t>RUBY</t></rPh></si>"#,
        r#"<si><t>Notes &amp; Footnotes</t></si>"#,
        r#"</sst>"#
    );

    let styles_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
        r#"<fills count="1"><fill><patternFill patternType="none"/></fill></fills>"#,
        r#"<borders count="1"><border/></borders>"#,
        r#"<cellXfs count="5"><xf/><xf/><xf/><xf/><xf/></cellXfs>"#,
        r#"</styleSheet>"#
    );

    let calc_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<calcChain xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<c r="C2" i="1"/><c r="A2" i="2"/>"#,
        r#"</calcChain>"#
    );

    let drawing_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<xdr:twoCellAnchor><xdr:pic><xdr:blipFill><a:blip r:embed="rId1"/></xdr:blipFill></xdr:pic></xdr:twoCellAnchor>"#,
        r#"</xdr:wsDr>"#
    );

    let png_bytes: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 1, 2, 3];
    let printer_bytes: Vec<u8> = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0xFF, 0x00];

    for (path, xml, ct) in [
        (&wb_path, wb_xml, WORKBOOK_CONTENT_TYPE),
        (&s1_path, s1_xml, WORKSHEET_CONTENT_TYPE),
        (&s2_path, s2_xml, WORKSHEET_CONTENT_TYPE),
        (&s3_path, s3_xml, WORKSHEET_CONTENT_TYPE),
        (&sst_path, sst_xml, SHARED_STRINGS_CT),
        (&styles_path, styles_xml, STYLES_CT),
        (&calc_path, calc_xml, CALC_CHAIN_CONTENT_TYPE),
        (&drawing_path, drawing_xml, DRAWING_CT),
    ] {
        pkg.write_part(
            path.clone(),
            xml.as_bytes().to_vec(),
            Some(ContentType::parse(ct).expect("valid")),
        )
        .expect("write xml part");
    }
    pkg.write_part(image_path.clone(), png_bytes, None)
        .expect("png");
    pkg.write_part(printer_path.clone(), printer_bytes, None)
        .expect("printer");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::parse(OFFICE_DOC_REL).expect("rt"), &wb_path, None);
    pkg.set_rels(&pkg_rels);

    let mut wb_rels = Relationships::empty(RelSource::Part(wb_path));
    for (rt, target) in [
        (WORKSHEET_REL_TYPE, &s1_path),
        (WORKSHEET_REL_TYPE, &s2_path),
        (WORKSHEET_REL_TYPE, &s3_path),
        (SHARED_STRINGS_REL_TYPE, &sst_path),
        (STYLES_REL_TYPE, &styles_path),
        (CALC_CHAIN_REL_TYPE, &calc_path),
    ] {
        wb_rels.add_internal(RelType::parse(rt).expect("rt"), target, None);
    }
    pkg.set_rels(&wb_rels);

    let mut s1_rels = Relationships::empty(RelSource::Part(s1_path));
    for (rt, target) in [
        (DRAWING_REL, &drawing_path),
        (PRINTER_SETTINGS_REL, &printer_path),
    ] {
        s1_rels.add_internal(RelType::parse(rt).expect("rt"), target, None);
    }
    pkg.set_rels(&s1_rels);

    let mut drawing_rels = Relationships::empty(RelSource::Part(drawing_path));
    drawing_rels.add_internal(RelType::parse(IMAGE_REL).expect("rt"), &image_path, None);
    pkg.set_rels(&drawing_rels);

    pkg.save().expect("save synthetic xlsx")
}

/// Builds a Strict OOXML (ISO/IEC 29500-1) `.xlsx` workbook.
fn strict_ooxml_xlsx() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let wb_path = PartPath::parse("/xl/workbook.xml").expect("valid");
    let s1_path = PartPath::parse("/xl/worksheets/sheet1.xml").expect("valid");

    let wb_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://purl.oclc.org/ooxml/spreadsheetml/main" "#,
        r#"xmlns:r="http://purl.oclc.org/ooxml/officeDocument/relationships">"#,
        r#"<sheets><sheet name="StrictSheet" sheetId="1" r:id="rId1"/></sheets>"#,
        r#"</workbook>"#
    );
    let s1_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://purl.oclc.org/ooxml/spreadsheetml/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><v>7</v></c></row></sheetData></worksheet>"#
    );

    pkg.write_part(
        wb_path.clone(),
        wb_xml.as_bytes().to_vec(),
        Some(ContentType::parse(WORKBOOK_CONTENT_TYPE).expect("valid")),
    )
    .expect("wb");
    pkg.write_part(
        s1_path.clone(),
        s1_xml.as_bytes().to_vec(),
        Some(ContentType::parse(WORKSHEET_CONTENT_TYPE).expect("valid")),
    )
    .expect("s1");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(
        RelType::parse(OFFICE_DOC_REL_STRICT).expect("rt"),
        &wb_path,
        None,
    );
    pkg.set_rels(&pkg_rels);

    let mut wb_rels = Relationships::empty(RelSource::Part(wb_path));
    wb_rels.add_internal(
        RelType::parse(WORKSHEET_REL_TYPE_STRICT).expect("rt"),
        &s1_path,
        None,
    );
    pkg.set_rels(&wb_rels);

    pkg.save().expect("save strict xlsx")
}

/// Recursively verifies that NO `LoroValue::Binary` and NO `b64:` inline payloads exist in `doc`.
fn assert_no_inline_binaries_in_loro(doc: &LoroDoc) {
    fn walk(val: &LoroValue, path: &str) {
        match val {
            LoroValue::Binary(bytes) => {
                panic!(
                    "forbidden LoroValue::Binary ({} bytes) at `{path}`",
                    bytes.len()
                );
            }
            LoroValue::String(s) => {
                assert!(
                    !s.as_str().contains("b64:"),
                    "forbidden `b64:` inline binary prefix at `{path}`"
                );
            }
            LoroValue::List(items) => {
                for (idx, item) in items.iter().enumerate() {
                    walk(item, &format!("{path}[{idx}]"));
                }
            }
            LoroValue::Map(map) => {
                for (k, v) in map.iter() {
                    walk(v, &format!("{path}.{k}"));
                }
            }
            _ => {}
        }
    }
    walk(&doc.get_deep_value(), "root");
}

#[test]
fn synthetic_workbook_noop_roundtrip_assets_and_projection() {
    let engine = SheetsEngine::new();
    let input = synthetic_workbook_xlsx();

    let report = verify_noop_roundtrip(&engine, &input).expect("byte-identical noop roundtrip");
    assert_eq!(report.identical_parts, report.part_count);
    // Both image1.png and printerSettings1.bin must be offloaded via AssetStore!
    assert_eq!(report.asset_puts, 2);
    assert_eq!(report.asset_gets, 2);

    let mut assets = FakeAssetStore::new();
    let doc = engine.import(&input, &mut assets).expect("import");
    assert_no_inline_binaries_in_loro(&doc);

    let proj = engine.project(&doc).expect("project");
    assert_eq!(proj.sheets.len(), 3);
    assert_eq!(proj.assets.len(), 2);
    assert_eq!(proj.sheets[0].name.as_str(), "Summary");
    assert_eq!(
        proj.sheets[0].used_range,
        Some((
            CellRef::parse("A1").expect("ref"),
            CellRef::parse("D3").expect("ref")
        ))
    );
    assert_eq!(
        proj.sheets[0]
            .cells
            .get(&CellRef::parse("B1").expect("ref")),
        Some(&CellValue::Text("FY 2026".to_owned()))
    );
    assert_eq!(
        proj.sheets[0]
            .cells
            .get(&CellRef::parse("C2").expect("ref")),
        Some(&CellValue::Formula {
            expression: "B2*2".to_owned(),
            cached: Some(Box::new(CachedValue::Number(2001.0))),
        })
    );
    let plain = proj.plain_text();
    assert!(plain.contains("Summary"));
    assert!(plain.contains("FY 2026"));
    assert!(plain.contains("2001"));
    assert!(!plain.contains("RUBY"));
}

#[test]
fn strict_ooxml_workbook_roundtrip_and_edits() {
    let engine = SheetsEngine::new();
    let input = strict_ooxml_xlsx();

    verify_noop_roundtrip(&engine, &input).expect("strict noop roundtrip");

    let op = SheetEditOp::SetCell {
        sheet_id: SheetId::parse("1").expect("id"),
        cell: CellRef::parse("B2").expect("ref"),
        value: CellValue::Text("Strict Text".to_owned()),
    };
    verify_surgical_edit(
        &engine,
        &input,
        &op,
        &[PartPath::parse("/xl/worksheets/sheet1.xml").expect("p")],
    )
    .expect("strict SetCell surgical edit");

    let mut assets = FakeAssetStore::new();
    let doc = engine.import(&input, &mut assets).expect("import");
    engine
        .apply_edit(
            &doc,
            &SheetEditOp::AddSheet {
                new_sheet_id: SheetId::parse("strict_2").expect("id"),
                name: SheetName::parse("StrictTwo").expect("name"),
                insert_at: None,
            },
            &mut assets,
        )
        .expect("add sheet");
    let exported = engine.export(&doc, &assets).expect("export");
    check_package_invariants(&exported, "strict.add_sheet").expect("invariants");

    let reimported = engine.import(&exported, &mut assets).expect("reimport");
    let proj = engine.project(&reimported).expect("project");
    assert_eq!(proj.sheets.len(), 2);
    assert_eq!(proj.sheets[1].name.as_str(), "StrictTwo");
}

#[test]
fn surgical_edit_set_cell_only_touches_target_worksheet_and_preserves_style() {
    let engine = SheetsEngine::new();
    let input = synthetic_workbook_xlsx();
    let sheet1 = PartPath::parse("/xl/worksheets/sheet1.xml").expect("p");

    let op = SheetEditOp::SetCell {
        sheet_id: SheetId::parse("1").expect("id"),
        cell: CellRef::parse("B2").expect("ref"),
        value: CellValue::Number(2500.75),
    };
    let report = verify_surgical_edit(&engine, &input, &op, std::slice::from_ref(&sheet1))
        .expect("surgical SetCell");
    assert_eq!(report.changed_parts, vec![sheet1.clone()]);
    assert!(report.untouched_identical_parts >= 10);

    // Verify B2 preserved s="2" style, A1 kept original t="s" verbatim, and calcChain.xml is intact.
    let mut assets = FakeAssetStore::new();
    let doc = engine.import(&input, &mut assets).expect("import");
    engine.apply_edit(&doc, &op, &mut assets).expect("apply");
    let exported = engine.export(&doc, &assets).expect("export");
    let pkg = OpcPackage::open(&exported).expect("open");
    let s1_xml =
        String::from_utf8(pkg.read_part(&sheet1).expect("read").into_owned()).expect("utf8");

    assert!(s1_xml.contains(r#"<c r="B2" s="2"><v>2500.75</v></c>"#));
    assert!(s1_xml.contains(r#"<c r="A1" t="s" s="1"><v>0</v></c>"#));
    assert!(s1_xml.contains(r#"<c r="D2" s="4"/>"#));
    assert!(s1_xml.contains(r#"<mergeCells count="1"><mergeCell ref="A3:B3"/></mergeCells>"#));
    assert!(pkg.has_part(&PartPath::parse("/xl/calcChain.xml").expect("calc")));
}

#[test]
fn surgical_edit_formula_drops_stale_calc_chain_cleanly() {
    let engine = SheetsEngine::new();
    let input = synthetic_workbook_xlsx();
    let op = SheetEditOp::SetCell {
        sheet_id: SheetId::parse("1").expect("id"),
        cell: CellRef::parse("C3").expect("ref"),
        value: CellValue::Formula {
            expression: "SUM(B2:C2)".to_owned(),
            cached: Some(Box::new(CachedValue::Number(3001.5))),
        },
    };
    let expected_dirty = vec![
        PartPath::parse("/xl/worksheets/sheet1.xml").expect("p"),
        PartPath::parse("/xl/calcChain.xml").expect("p"),
        PartPath::parse("/xl/_rels/workbook.xml.rels").expect("p"),
        PartPath::content_types(),
    ];
    let report = verify_surgical_edit(&engine, &input, &op, &expected_dirty).expect("formula edit");
    assert_eq!(report.touched_parts.len(), 4);

    let mut assets = FakeAssetStore::new();
    let doc = engine.import(&input, &mut assets).expect("import");
    engine.apply_edit(&doc, &op, &mut assets).expect("apply");
    let exported = engine.export(&doc, &assets).expect("export");
    let pkg = OpcPackage::open(&exported).expect("open");
    assert!(!pkg.has_part(&PartPath::parse("/xl/calcChain.xml").expect("p")));
}

#[test]
fn surgical_edits_cover_clear_add_rename_reorder_delete_and_replace_media() {
    let engine = SheetsEngine::new();
    let input = synthetic_workbook_xlsx();

    // 1. ClearCell on plain cell B2: only sheet1.xml changes.
    verify_surgical_edit(
        &engine,
        &input,
        &SheetEditOp::ClearCell {
            sheet_id: SheetId::parse("1").expect("id"),
            cell: CellRef::parse("B2").expect("ref"),
        },
        &[PartPath::parse("/xl/worksheets/sheet1.xml").expect("p")],
    )
    .expect("ClearCell");

    // 2. RenameSheet: only workbook.xml changes.
    verify_surgical_edit(
        &engine,
        &input,
        &SheetEditOp::RenameSheet {
            sheet_id: SheetId::parse("2").expect("id"),
            new_name: SheetName::parse("Monthly Details").expect("name"),
        },
        &[PartPath::parse("/xl/workbook.xml").expect("p")],
    )
    .expect("RenameSheet");

    // 3. ReorderSheet: only workbook.xml changes.
    verify_surgical_edit(
        &engine,
        &input,
        &SheetEditOp::ReorderSheet {
            sheet_id: SheetId::parse("3").expect("id"),
            to_index: 0,
        },
        &[PartPath::parse("/xl/workbook.xml").expect("p")],
    )
    .expect("ReorderSheet");

    // 4. ReplaceMediaAsset (same content type): only /xl/media/image1.png changes.
    let new_png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 9, 8, 7, 6];
    verify_surgical_edit(
        &engine,
        &input,
        &SheetEditOp::ReplaceMediaAsset {
            part_path: PartPath::parse("/xl/media/image1.png").expect("p"),
            bytes: new_png,
            content_type: ContentType::parse("image/png").expect("ct"),
        },
        &[PartPath::parse("/xl/media/image1.png").expect("p")],
    )
    .expect("ReplaceMediaAsset");

    // 5. AddSheet + DeleteSheet full lifecycle check with OPC invariants.
    let mut assets = FakeAssetStore::new();
    let doc = engine.import(&input, &mut assets).expect("import");
    let add_summary = engine
        .apply_edit(
            &doc,
            &SheetEditOp::AddSheet {
                new_sheet_id: SheetId::parse("forecast").expect("id"),
                name: SheetName::parse("Forecast").expect("name"),
                insert_at: Some(1),
            },
            &mut assets,
        )
        .expect("AddSheet");
    assert_eq!(add_summary.touched_parts.len(), 4);

    let after_add = engine.export(&doc, &assets).expect("export after add");
    check_package_invariants(&after_add, "after_add_sheet").expect("invariants");
    let proj_add = engine
        .project(&engine.import(&after_add, &mut assets).expect("reimport"))
        .expect("project");
    let names_add: Vec<&str> = proj_add.sheets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names_add,
        vec!["Summary", "Forecast", "Details", "Assumptions"]
    );

    // Delete Sheet 1 (which has sheet1.xml.rels AND formulas -> drops sheet1, sheet1.xml.rels, calcChain).
    engine
        .apply_edit(
            &doc,
            &SheetEditOp::DeleteSheet {
                sheet_id: SheetId::parse("1").expect("id"),
            },
            &mut assets,
        )
        .expect("DeleteSheet");
    let after_del = engine.export(&doc, &assets).expect("export after delete");
    check_package_invariants(&after_del, "after_delete_sheet").expect("invariants");
    let proj_del = engine
        .project(&engine.import(&after_del, &mut assets).expect("reimport"))
        .expect("project");
    let names_del: Vec<&str> = proj_del.sheets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names_del, vec!["Forecast", "Details", "Assumptions"]);
}

#[test]
fn multi_peer_crdt_convergence_across_concurrent_cell_and_sheet_ops() {
    let engine = SheetsEngine::new();
    let input = synthetic_workbook_xlsx();

    let peer_a = vec![
        SheetEditOp::SetCell {
            sheet_id: SheetId::parse("1").expect("id"),
            cell: CellRef::parse("B2").expect("ref"),
            value: CellValue::Number(1111.0),
        },
        SheetEditOp::AddSheet {
            new_sheet_id: SheetId::parse("peer_a_sheet").expect("id"),
            name: SheetName::parse("SharedName").expect("name"),
            insert_at: Some(1),
        },
        SheetEditOp::SetCell {
            sheet_id: SheetId::parse("peer_a_sheet").expect("id"),
            cell: CellRef::parse("A1").expect("ref"),
            value: CellValue::Text("From Peer A".to_owned()),
        },
    ];

    let peer_b = vec![
        SheetEditOp::SetCell {
            sheet_id: SheetId::parse("1").expect("id"),
            cell: CellRef::parse("E5").expect("ref"),
            value: CellValue::Bool(true),
        },
        // Deliberately collides case-insensitively with Peer A's new sheet name!
        SheetEditOp::AddSheet {
            new_sheet_id: SheetId::parse("peer_b_sheet").expect("id"),
            name: SheetName::parse("sharedname").expect("name"),
            insert_at: Some(2),
        },
        SheetEditOp::RenameSheet {
            sheet_id: SheetId::parse("2").expect("id"),
            new_name: SheetName::parse("Details Updated").expect("name"),
        },
    ];

    let peer_c = vec![
        SheetEditOp::SetCell {
            sheet_id: SheetId::parse("1").expect("id"),
            cell: CellRef::parse("B2").expect("ref"),
            value: CellValue::Formula {
                expression: "500+600".to_owned(),
                cached: Some(Box::new(CachedValue::Number(1100.0))),
            },
        },
        SheetEditOp::ReorderSheet {
            sheet_id: SheetId::parse("3").expect("id"),
            to_index: 0,
        },
        SheetEditOp::ClearCell {
            sheet_id: SheetId::parse("2").expect("id"),
            cell: CellRef::parse("B1").expect("ref"),
        },
    ];

    let report = verify_multi_peer_convergence(&engine, &input, &[&peer_a, &peer_b, &peer_c])
        .expect("3-peer convergence");
    assert_eq!(report.peer_count, 3);
    assert_eq!(report.schedules_tested, 4);
    assert!(report.converged_part_count >= 10);
}

#[test]
fn concurrent_all_sheet_deletion_still_exports_valid_opc_archive() {
    let engine = SheetsEngine::new();
    let input = synthetic_workbook_xlsx();
    // Delete sheet 3 first so only 2 sheets remain, then two peers concurrently delete the last two.
    let mut assets = FakeAssetStore::new();
    let doc = engine.import(&input, &mut assets).expect("import");
    engine
        .apply_edit(
            &doc,
            &SheetEditOp::DeleteSheet {
                sheet_id: SheetId::parse("3").expect("id"),
            },
            &mut assets,
        )
        .expect("delete 3");
    let two_sheet_xlsx = engine.export(&doc, &assets).expect("export");

    let peer_a = vec![SheetEditOp::DeleteSheet {
        sheet_id: SheetId::parse("1").expect("id"),
    }];
    let peer_b = vec![SheetEditOp::DeleteSheet {
        sheet_id: SheetId::parse("2").expect("id"),
    }];

    verify_crdt_convergence(&engine, &two_sheet_xlsx, &peer_a, &peer_b)
        .expect("concurrent delete of all sheets converges to valid workbook");
}

#[test]
fn asset_store_fault_injection_surfaces_hash_mismatch_and_not_found() {
    let engine = SheetsEngine::new();
    let input = synthetic_workbook_xlsx();
    let mut assets = FakeAssetStore::new();
    let doc = engine.import(&input, &mut assets).expect("import");

    let proj = engine.project(&doc).expect("project");
    let (_, first_desc) = &proj.assets[0];

    assets.corrupt_blob(&first_desc.blob_ref, b"corrupted bytes".to_vec());
    let err = engine
        .export(&doc, &assets)
        .expect_err("corrupted blob must fail export");
    assert!(matches!(
        err,
        SheetsError::Opc(OpcError::Asset(AssetError::HashMismatch { .. }))
    ));

    let empty_store = FakeAssetStore::new();
    let err = engine
        .export(&doc, &empty_store)
        .expect_err("missing blob must fail export");
    assert!(matches!(
        err,
        SheetsError::Opc(OpcError::Asset(AssetError::NotFound(_)))
    ));
}

#[test]
fn rejects_non_workbook_package_with_not_workbook_error() {
    let mut pkg = OpcPackage::new();
    let doc_path = PartPath::parse("/word/document.xml").expect("valid");
    pkg.write_part(
        doc_path.clone(),
        b"<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"/>"
            .to_vec(),
        Some(
            ContentType::parse(
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
            )
            .expect("ct"),
        ),
    )
    .expect("write");
    let mut rels = Relationships::empty(RelSource::Package);
    rels.add_internal(RelType::parse(OFFICE_DOC_REL).expect("rt"), &doc_path, None);
    pkg.set_rels(&rels);

    let engine = SheetsEngine::new();
    let mut assets = FakeAssetStore::new();
    let err = engine
        .import(&pkg.save().expect("save"), &mut assets)
        .expect_err("docx rejected by sheets engine");
    assert!(matches!(err, SheetsError::NotWorkbook { .. }));
}

struct ExactPartVisualHook;

impl VisualDiffHook for ExactPartVisualHook {
    fn compare(
        &self,
        _entry_id: &str,
        before_package: &[u8],
        after_package: &[u8],
    ) -> Result<VisualDiffScore, String> {
        let before = OpcPackage::open(before_package).map_err(|e| e.to_string())?;
        let after = OpcPackage::open(after_package).map_err(|e| e.to_string())?;
        let diffs = diff_packages(&before, &after);
        if diffs.is_empty() {
            Ok(VisualDiffScore {
                ssim: 1.0,
                max_pixel_delta: 0,
                notes: Some("byte-identical OPC parts".to_owned()),
            })
        } else {
            Err(format!("{} part diffs", diffs.len()))
        }
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .expect("crates/office/sheets/core is 4 levels below repo root")
        .to_path_buf()
}

fn collect_xlsx_files_recursive(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_xlsx_files_recursive(&path, out);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("xlsx"))
        {
            out.push(path);
        }
    }
}

fn load_real_xlsx_corpus_entries() -> Vec<CorpusEntry> {
    let root = repo_root();
    let mut entries = Vec::new();

    // 1. Standalone real-world & feature .xlsx fixtures.
    let fixtures_dir = root.join("apps/web/src/features/block-spreadsheet/core/xlsx-fixtures");
    let mut xlsx_paths = Vec::new();
    collect_xlsx_files_recursive(&fixtures_dir, &mut xlsx_paths);
    for path in xlsx_paths {
        let rel = path
            .strip_prefix(&fixtures_dir)
            .unwrap_or(&path)
            .display()
            .to_string();
        let bytes = std::fs::read(&path).expect("read xlsx fixture");
        // Only include archives whose inputs satisfy baseline OPC invariants; deliberately broken
        // third-party fixtures (e.g. missing calcChain target) are tested separately.
        if check_package_invariants(&bytes, "corpus.prefilter").is_ok() {
            entries.push(CorpusEntry {
                id: format!("xlsx-fixtures/{rel}"),
                bytes,
            });
        }
    }

    // 2. Embedded Excel chart workbooks extracted from real .pptx corpus archives!
    let pptx_corpus_dir = root.join("crates/engines/pptx/pptx_engine/tests/corpus");
    for subdir in ["generated", "wild"] {
        let dir = pptx_corpus_dir.join(subdir);
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut pptx_paths: Vec<PathBuf> = read_dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("pptx"))
            })
            .collect();
        pptx_paths.sort();

        for pptx_path in pptx_paths {
            let pptx_bytes = std::fs::read(&pptx_path).expect("read pptx");
            let Ok(pkg) = OpcPackage::open(&pptx_bytes) else {
                continue;
            };
            let pptx_name = pptx_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown.pptx");
            let mut part_paths: Vec<PartPath> = pkg
                .part_paths()
                .filter(|p| {
                    p.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("xlsx"))
                })
                .cloned()
                .collect();
            part_paths.sort();

            for part_path in part_paths {
                let Ok(xlsx_cow) = pkg.read_part(&part_path) else {
                    continue;
                };
                let xlsx_bytes = xlsx_cow.into_owned();
                if check_package_invariants(&xlsx_bytes, "corpus.embedded.prefilter").is_ok() {
                    entries.push(CorpusEntry {
                        id: format!("pptx-embedded/{subdir}/{pptx_name}::{}", part_path.as_str()),
                        bytes: xlsx_bytes,
                    });
                }
            }
        }
    }

    entries
}

#[test]
fn real_world_xlsx_and_embedded_pptx_corpus_roundtrips_byte_identically() {
    let engine = SheetsEngine::new();
    let mut entries = vec![
        CorpusEntry {
            id: "synthetic/rich-workbook.xlsx".to_owned(),
            bytes: synthetic_workbook_xlsx(),
        },
        CorpusEntry {
            id: "synthetic/strict-ooxml.xlsx".to_owned(),
            bytes: strict_ooxml_xlsx(),
        },
    ];
    let real_entries = load_real_xlsx_corpus_entries();
    assert!(
        real_entries.len() >= 40,
        "expected >= 40 real .xlsx corpus entries, found {}",
        real_entries.len()
    );
    entries.extend(real_entries);

    let mut scorecard = NoopScorecardHook;
    let report = run_corpus(
        &engine,
        &entries,
        Some(&ExactPartVisualHook),
        Some(&mut scorecard),
    );
    eprintln!(
        "sheets_core corpus: {}/{} passed ({} failed)",
        report.passed, report.total, report.failed
    );

    let failures: Vec<String> = report
        .entries
        .iter()
        .filter(|e| !e.passed)
        .map(|e| format!("{}: {:?}", e.id, e.error))
        .collect();
    assert!(
        report.all_passed(),
        "corpus failed {}/{} entries:\n{}",
        report.failed,
        report.total,
        failures.join("\n")
    );

    // Verify Loro binary hygiene across representative real-world workbooks with media/charts/bins.
    for entry in entries.iter().take(15) {
        let mut assets = FakeAssetStore::new();
        let doc = engine.import(&entry.bytes, &mut assets).expect("import");
        assert_no_inline_binaries_in_loro(&doc);
        let snapshot = doc.export(ExportMode::Snapshot).expect("snapshot");
        assert!(!snapshot.is_empty());
    }
}

fn arb_cell_ref() -> impl Strategy<Value = CellRef> {
    (1u32..=8, 1u32..=8).prop_map(|(col, row)| CellRef::new(col, row).expect("valid"))
}

fn arb_cell_value() -> impl Strategy<Value = CellValue> {
    prop_oneof![
        Just(CellValue::Empty),
        (-10_000i32..=10_000i32).prop_map(|n| CellValue::Number(f64::from(n) / 4.0)),
        "[A-Za-z0-9 &<>'\"\\n\\t]{0,16}".prop_map(CellValue::Text),
        any::<bool>().prop_map(CellValue::Bool),
        prop_oneof![
            Just("#DIV/0!".to_owned()),
            Just("#REF!".to_owned()),
            Just("#N/A".to_owned()),
        ]
        .prop_map(CellValue::Error),
        (1u32..=5, 1u32..=5).prop_map(|(a, b)| CellValue::Formula {
            expression: format!("SUM(A{a}:B{b})"),
            cached: Some(Box::new(CachedValue::Number(f64::from(a + b)))),
        }),
    ]
}

fn arb_peer_ops(peer_tag: &'static str) -> impl Strategy<Value = Vec<SheetEditOp>> {
    let sheet_ids = prop_oneof![
        Just(SheetId::parse("1").expect("id")),
        Just(SheetId::parse("2").expect("id")),
        Just(SheetId::parse("3").expect("id")),
    ];

    let op = prop_oneof![
        4 => (sheet_ids.clone(), arb_cell_ref(), arb_cell_value()).prop_map(
            |(sheet_id, cell, value)| SheetEditOp::SetCell {
                sheet_id,
                cell,
                value,
            }
        ),
        2 => (sheet_ids.clone(), arb_cell_ref()).prop_map(|(sheet_id, cell)| {
            SheetEditOp::ClearCell { sheet_id, cell }
        }),
        1 => (1u32..=3, 1u32..=4).prop_map(move |(n, idx)| SheetEditOp::RenameSheet {
            sheet_id: SheetId::parse(&n.to_string()).expect("id"),
            new_name: SheetName::parse(&format!("{peer_tag}_{idx}")).expect("name"),
        }),
        1 => (1u32..=3, 0usize..3).prop_map(|(n, to_index)| SheetEditOp::ReorderSheet {
            sheet_id: SheetId::parse(&n.to_string()).expect("id"),
            to_index,
        }),
    ];

    prop::collection::vec(op, 1..=6)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn proptest_concurrent_cell_and_sheet_edits_always_converge(
        ops_a in arb_peer_ops("PeerA"),
        ops_b in arb_peer_ops("PeerB"),
        add_a in any::<bool>(),
        add_b in any::<bool>(),
    ) {
        let engine = SheetsEngine::new();
        let input = synthetic_workbook_xlsx();

        let mut peer_a = ops_a;
        let mut peer_b = ops_b;

        if add_a {
            peer_a.push(SheetEditOp::AddSheet {
                new_sheet_id: SheetId::parse("prop_a").expect("id"),
                name: SheetName::parse("PropAdded").expect("name"),
                insert_at: Some(0),
            });
        }
        if add_b {
            peer_b.push(SheetEditOp::AddSheet {
                new_sheet_id: SheetId::parse("prop_b").expect("id"),
                // Deliberately test concurrent case-insensitive name collision when both add!
                name: SheetName::parse("propadded").expect("name"),
                insert_at: None,
            });
        }

        // Filter out per-peer local validation errors (e.g. duplicate rename within one peer).
        let filter_valid = |ops: Vec<SheetEditOp>| -> Vec<SheetEditOp> {
            let mut assets = FakeAssetStore::new();
            let doc = engine.import(&input, &mut assets).expect("import");
            ops.into_iter()
                .filter(|op| engine.apply_edit(&doc, op, &mut assets).is_ok())
                .collect()
        };
        let valid_a = filter_valid(peer_a);
        let valid_b = filter_valid(peer_b);

        let report = verify_crdt_convergence(&engine, &input, &valid_a, &valid_b);
        prop_assert!(report.is_ok(), "CRDT convergence failed: {:?}", report.err());
    }
}
