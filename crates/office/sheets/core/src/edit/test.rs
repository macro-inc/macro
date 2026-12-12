use opc_core::{
    AssetDescriptor, AssetError, AssetStore, ContentType, OfficeEngine, OpcPackage, PartPath,
    RelSource, RelType, Relationships, Sha256Hex,
};

use super::*;
use crate::SheetsEngine;
use crate::types::{
    CachedValue, CellRef, CellValue, SheetId, SheetName, WORKBOOK_CONTENT_TYPE,
    WORKSHEET_CONTENT_TYPE, WORKSHEET_REL_TYPE,
};

#[derive(Default)]
struct MemoryAssetStore {
    blobs: std::collections::HashMap<String, Vec<u8>>,
    next_id: u64,
}

impl AssetStore for MemoryAssetStore {
    fn put_asset(
        &mut self,
        bytes: &[u8],
        content_type: &ContentType,
    ) -> Result<AssetDescriptor, AssetError> {
        self.next_id += 1;
        let id = format!("blob-{}", self.next_id);
        let sha256 = Sha256Hex::digest(bytes);
        self.blobs.insert(id.clone(), bytes.to_vec());
        Ok(AssetDescriptor {
            blob_ref: opc_core::BlobRef::parse(&id).expect("valid"),
            sha256,
            content_type: content_type.clone(),
            byte_len: bytes.len() as u64,
        })
    }

    fn get_asset(
        &self,
        blob_ref: &opc_core::BlobRef,
        _expected_sha256: &Sha256Hex,
    ) -> Result<Vec<u8>, AssetError> {
        self.blobs
            .get(blob_ref.as_str())
            .cloned()
            .ok_or_else(|| AssetError::NotFound(blob_ref.clone()))
    }
}

fn minimal_two_sheet_xlsx() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let wb_path = PartPath::parse("/xl/workbook.xml").expect("valid");
    let s1_path = PartPath::parse("/xl/worksheets/sheet1.xml").expect("valid");
    let s2_path = PartPath::parse("/xl/worksheets/sheet2.xml").expect("valid");

    let wb_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets>"#,
        r#"<sheet name="Alpha" sheetId="1" r:id="rId1"/>"#,
        r#"<sheet name="Beta" sheetId="2" r:id="rId2"/>"#,
        r#"</sheets></workbook>"#
    );
    let s1_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1" s="2"><v>10</v></c></row></sheetData></worksheet>"#
    );
    let s2_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><v>20</v></c></row></sheetData></worksheet>"#
    );

    pkg.write_part(
        wb_path.clone(),
        wb_xml.as_bytes().to_vec(),
        Some(ContentType::parse(WORKBOOK_CONTENT_TYPE).expect("ct")),
    )
    .expect("wb");
    pkg.write_part(
        s1_path.clone(),
        s1_xml.as_bytes().to_vec(),
        Some(ContentType::parse(WORKSHEET_CONTENT_TYPE).expect("ct")),
    )
    .expect("s1");
    pkg.write_part(
        s2_path.clone(),
        s2_xml.as_bytes().to_vec(),
        Some(ContentType::parse(WORKSHEET_CONTENT_TYPE).expect("ct")),
    )
    .expect("s2");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(
        RelType::parse(
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument",
        )
        .expect("rt"),
        &wb_path,
        None,
    );
    pkg.set_rels(&pkg_rels);

    let mut wb_rels = Relationships::empty(RelSource::Part(wb_path));
    wb_rels.add_internal(
        RelType::parse(WORKSHEET_REL_TYPE).expect("rt"),
        &s1_path,
        None,
    );
    wb_rels.add_internal(
        RelType::parse(WORKSHEET_REL_TYPE).expect("rt"),
        &s2_path,
        None,
    );
    pkg.set_rels(&wb_rels);

    pkg.save().expect("save")
}

#[test]
fn error_conditions_are_enforced_without_mutating_state() {
    let engine = SheetsEngine::new();
    let mut assets = MemoryAssetStore::default();
    let doc = engine
        .import(&minimal_two_sheet_xlsx(), &mut assets)
        .expect("import");

    // Non-finite number rejected.
    let err = engine
        .apply_edit(
            &doc,
            &SheetEditOp::SetCell {
                sheet_id: SheetId::parse("1").expect("id"),
                cell: CellRef::parse("A1").expect("ref"),
                value: CellValue::Number(f64::NAN),
            },
            &mut assets,
        )
        .expect_err("NaN rejected");
    assert!(matches!(err, SheetsError::NonFiniteNumber(_)));

    // Duplicate case-insensitive sheet name on RenameSheet rejected.
    let err = engine
        .apply_edit(
            &doc,
            &SheetEditOp::RenameSheet {
                sheet_id: SheetId::parse("1").expect("id"),
                new_name: SheetName::parse("beta").expect("name"),
            },
            &mut assets,
        )
        .expect_err("duplicate sheet name rejected");
    assert!(matches!(err, SheetsError::DuplicateSheetName(_)));

    // Deleting one sheet succeeds, then deleting the last remaining sheet is rejected.
    engine
        .apply_edit(
            &doc,
            &SheetEditOp::DeleteSheet {
                sheet_id: SheetId::parse("2").expect("id"),
            },
            &mut assets,
        )
        .expect("delete sheet 2");

    let err = engine
        .apply_edit(
            &doc,
            &SheetEditOp::DeleteSheet {
                sheet_id: SheetId::parse("1").expect("id"),
            },
            &mut assets,
        )
        .expect_err("cannot delete last sheet");
    assert!(matches!(err, SheetsError::CannotDeleteLastSheet(_)));

    // Out-of-bounds reorder rejected.
    let err = engine
        .apply_edit(
            &doc,
            &SheetEditOp::ReorderSheet {
                sheet_id: SheetId::parse("1").expect("id"),
                to_index: 5,
            },
            &mut assets,
        )
        .expect_err("oob reorder");
    assert!(matches!(err, SheetsError::SheetIndexOutOfBounds { .. }));

    // Formula edit + projection round-trip.
    engine
        .apply_edit(
            &doc,
            &SheetEditOp::SetCell {
                sheet_id: SheetId::parse("1").expect("id"),
                cell: CellRef::parse("B2").expect("ref"),
                value: CellValue::Formula {
                    expression: "=A1*3".to_owned(),
                    cached: Some(Box::new(CachedValue::Number(30.0))),
                },
            },
            &mut assets,
        )
        .expect("set formula");

    let proj = engine.project(&doc).expect("project");
    assert_eq!(proj.sheets.len(), 1);
    assert_eq!(
        proj.sheets[0]
            .cells
            .get(&CellRef::parse("B2").expect("ref")),
        Some(&CellValue::Formula {
            expression: "A1*3".to_owned(),
            cached: Some(Box::new(CachedValue::Number(30.0))),
        })
    );
}
