use loro::LoroDoc;
use model_file_type::FileType;

use super::{
    OfficeFormat, SHEETS_CONTENT_TYPE, SHEETS_MACRO_CONTENT_TYPE, SLIDES_CONTENT_TYPE,
    WORD_CONTENT_TYPE, has_unified_office_schema,
};

#[test]
fn maps_supported_file_types_and_rejects_others() {
    assert_eq!(
        OfficeFormat::from_file_type(FileType::Docx),
        Some(OfficeFormat::Word)
    );
    assert_eq!(
        OfficeFormat::from_file_type(FileType::Pptx),
        Some(OfficeFormat::Slides)
    );
    assert_eq!(
        OfficeFormat::from_file_type(FileType::Xlsx),
        Some(OfficeFormat::Sheets)
    );
    assert_eq!(
        OfficeFormat::from_file_type(FileType::Xlsm),
        Some(OfficeFormat::Sheets)
    );

    assert_eq!(OfficeFormat::from_file_type(FileType::Pdf), None);
    assert_eq!(OfficeFormat::from_file_type(FileType::Md), None);
    assert_eq!(OfficeFormat::from_file_type(FileType::Doc), None);
    assert_eq!(OfficeFormat::from_file_type(FileType::Ppt), None);
    assert_eq!(OfficeFormat::from_file_type(FileType::Xls), None);
    assert_eq!(OfficeFormat::from_file_type(FileType::Spreadsheet), None);
}

#[test]
fn parses_file_type_strings_case_insensitively() {
    for (raw, expected) in [
        ("docx", Some(OfficeFormat::Word)),
        ("DOCX", Some(OfficeFormat::Word)),
        (".Docx", Some(OfficeFormat::Word)),
        ("pptx", Some(OfficeFormat::Slides)),
        ("PPTX", Some(OfficeFormat::Slides)),
        (".pptx", Some(OfficeFormat::Slides)),
        ("xlsx", Some(OfficeFormat::Sheets)),
        ("Xlsx", Some(OfficeFormat::Sheets)),
        (".XLSX", Some(OfficeFormat::Sheets)),
        ("xlsm", Some(OfficeFormat::Sheets)),
        ("XLSM", Some(OfficeFormat::Sheets)),
        (".Xlsm", Some(OfficeFormat::Sheets)),
        ("..docx", None),
        ("", None),
        ("pdf", None),
        ("doc", None),
        ("spreadsheet", None),
    ] {
        assert_eq!(OfficeFormat::from_file_type_str(raw), expected, "raw={raw}");
    }
}

#[test]
fn exposes_canonical_ooxml_mime_types_and_extensions_preserving_xlsm() {
    assert_eq!(OfficeFormat::Word.file_type(), FileType::Docx);
    assert_eq!(OfficeFormat::Word.extension(), "docx");
    assert_eq!(OfficeFormat::Word.to_string(), "docx");
    assert_eq!(
        OfficeFormat::Word.content_type().as_str(),
        WORD_CONTENT_TYPE
    );

    assert_eq!(OfficeFormat::Slides.file_type(), FileType::Pptx);
    assert_eq!(OfficeFormat::Slides.extension(), "pptx");
    assert_eq!(OfficeFormat::Slides.to_string(), "pptx");
    assert_eq!(
        OfficeFormat::Slides.content_type().as_str(),
        SLIDES_CONTENT_TYPE
    );

    assert_eq!(OfficeFormat::Sheets.file_type(), FileType::Xlsx);
    assert_eq!(OfficeFormat::Sheets.extension(), "xlsx");
    assert_eq!(OfficeFormat::Sheets.to_string(), "xlsx");
    assert_eq!(
        OfficeFormat::Sheets.content_type().as_str(),
        SHEETS_CONTENT_TYPE
    );

    assert_eq!(
        OfficeFormat::Sheets.export_extension_for_file_type(Some("xlsm")),
        "xlsm"
    );
    assert_eq!(
        OfficeFormat::Sheets.export_extension_for_file_type(Some(".XLSM")),
        "xlsm"
    );
    assert_eq!(
        OfficeFormat::Sheets
            .export_content_type_for_file_type(Some("xlsm"))
            .as_str(),
        SHEETS_MACRO_CONTENT_TYPE
    );
    assert_eq!(
        OfficeFormat::Sheets
            .export_content_type_for_file_type(Some("xlsx"))
            .as_str(),
        SHEETS_CONTENT_TYPE
    );
}

#[test]
fn detects_unified_office_schema_and_distinguishes_legacy_rooms() {
    let empty = LoroDoc::new();
    assert!(!has_unified_office_schema(OfficeFormat::Word, &empty));
    assert!(!has_unified_office_schema(OfficeFormat::Slides, &empty));
    assert!(!has_unified_office_schema(OfficeFormat::Sheets, &empty));

    // Legacy docxMeta v2 room (or v3 room with residual b64: entries) must NOT report unified v3.
    let legacy_docx = LoroDoc::new();
    let docx_meta = legacy_docx.get_map("docxMeta");
    docx_meta.insert("formatVersion", 2.0_f64).expect("insert");
    legacy_docx
        .get_map("wordParts")
        .insert("/word/document.xml", "<!--docx-blocks-->")
        .expect("insert");
    legacy_docx.commit();
    assert!(!has_unified_office_schema(OfficeFormat::Word, &legacy_docx));

    let v3_with_b64 = LoroDoc::new();
    v3_with_b64
        .get_map("docxMeta")
        .insert("formatVersion", 3.0_f64)
        .expect("insert");
    v3_with_b64
        .get_map("wordParts")
        .insert("/word/document.xml", "<!--docx-blocks-->")
        .expect("insert");
    v3_with_b64
        .get_map("wordParts")
        .insert("/word/media/image1.png", "b64:AAAA")
        .expect("insert");
    v3_with_b64.commit();
    assert!(!has_unified_office_schema(OfficeFormat::Word, &v3_with_b64));

    // Canonical v3 docxMeta room returns true only for Word.
    let unified_docx = LoroDoc::new();
    unified_docx
        .get_map("docxMeta")
        .insert("formatVersion", 3.0_f64)
        .expect("insert");
    unified_docx
        .get_map("wordParts")
        .insert("/word/document.xml", "<!--docx-blocks-->")
        .expect("insert");
    unified_docx.commit();
    assert!(has_unified_office_schema(OfficeFormat::Word, &unified_docx));
    assert!(!has_unified_office_schema(
        OfficeFormat::Slides,
        &unified_docx
    ));
    assert!(!has_unified_office_schema(
        OfficeFormat::Sheets,
        &unified_docx
    ));

    // Legacy pptxMeta format 2 room (or format 3 with inline b64:) must NOT count as unified.
    let legacy_pptx = LoroDoc::new();
    legacy_pptx
        .get_map("pptxMeta")
        .insert("format", "2")
        .expect("insert");
    legacy_pptx
        .get_map("pptxParts")
        .insert("/ppt/presentation.xml", "<p:presentation/>")
        .expect("insert");
    legacy_pptx.commit();
    assert!(!has_unified_office_schema(
        OfficeFormat::Slides,
        &legacy_pptx
    ));

    let b64_pptx = LoroDoc::new();
    b64_pptx
        .get_map("pptxMeta")
        .insert("format", "3")
        .expect("insert");
    b64_pptx
        .get_map("pptxParts")
        .insert("/ppt/media/a.png", "b64:AAAA")
        .expect("insert");
    b64_pptx.commit();
    assert!(!has_unified_office_schema(OfficeFormat::Slides, &b64_pptx));

    // Unified pptxMeta format 3 room returns true only for Slides.
    let unified_pptx = LoroDoc::new();
    unified_pptx
        .get_map("pptxMeta")
        .insert("format", "3")
        .expect("insert");
    unified_pptx
        .get_map("pptxParts")
        .insert("/ppt/presentation.xml", "<p:presentation/>")
        .expect("insert");
    unified_pptx.commit();
    assert!(has_unified_office_schema(
        OfficeFormat::Slides,
        &unified_pptx
    ));
    assert!(!has_unified_office_schema(
        OfficeFormat::Word,
        &unified_pptx
    ));
    assert!(!has_unified_office_schema(
        OfficeFormat::Sheets,
        &unified_pptx
    ));

    // Unified sheetsMeta room returns true only for Sheets.
    let sheets_doc = LoroDoc::new();
    let meta = sheets_doc.get_map("sheetsMeta");
    meta.insert("schema_version", 1_i64).expect("insert");
    meta.insert("main_part", "/xl/workbook.xml")
        .expect("insert");
    sheets_doc.commit();
    assert!(has_unified_office_schema(OfficeFormat::Sheets, &sheets_doc));
    assert!(!has_unified_office_schema(OfficeFormat::Word, &sheets_doc));
    assert!(!has_unified_office_schema(
        OfficeFormat::Slides,
        &sheets_doc
    ));
}
