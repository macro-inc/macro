use model_file_type::FileType;

use super::{OfficeFormat, SHEETS_CONTENT_TYPE, SLIDES_CONTENT_TYPE, WORD_CONTENT_TYPE};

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
fn exposes_canonical_ooxml_mime_types_and_extensions() {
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
}
