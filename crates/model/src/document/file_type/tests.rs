use super::*;

#[test]
fn test_clean_document_name() {
    assert_eq!(
        FileType::clean_document_name("report.docx").as_deref(),
        Some("report")
    );
    assert_eq!(
        FileType::clean_document_name("proposal.pdf").as_deref(),
        Some("proposal")
    );
    assert_eq!(
        FileType::clean_document_name("testing.md").as_deref(),
        Some("testing")
    );
    assert_eq!(
        FileType::clean_document_name("testing.py").as_deref(),
        Some("testing")
    );
    assert_eq!(
        FileType::clean_document_name("testing.html").as_deref(),
        Some("testing")
    );
    assert_eq!(
        FileType::clean_document_name("testing.txt").as_deref(),
        Some("testing")
    );
    assert_eq!(
        FileType::clean_document_name("notes.backup.pdf").as_deref(),
        Some("notes.backup")
    );

    assert_eq!(
        FileType::clean_document_name("proposal.PDF").as_deref(),
        Some("proposal")
    );
    assert_eq!(
        FileType::clean_document_name("report.Docx").as_deref(),
        Some("report")
    );
    assert_eq!(
        FileType::clean_document_name("testing.random").as_deref(),
        None
    );
    assert_eq!(FileType::clean_document_name("note."), None);
    assert_eq!(FileType::clean_document_name(""), None);
    assert_eq!(FileType::clean_document_name("testing"), None);
    assert_eq!(
        FileType::clean_document_name("testing.zip").as_deref(),
        Some("testing")
    );
    assert_eq!(
        FileType::clean_document_name("testing.tar.gz").as_deref(),
        Some("testing")
    );
    assert_eq!(
        FileType::clean_document_name("testing.js.map").as_deref(),
        Some("testing")
    );
}

#[test]
fn test_is_suffix_match() {
    assert!(FileType::is_suffix_match("testing.docx"));
    assert!(FileType::is_suffix_match("testing.pdf"));
    assert!(FileType::is_suffix_match("testing.md"));
    assert!(FileType::is_suffix_match("testing.canvas"));
    assert!(FileType::is_suffix_match("testing.coffee"));
    assert!(FileType::is_suffix_match("testing.cson"));
    assert!(FileType::is_suffix_match("testing.iced"));
    assert!(FileType::is_suffix_match("testing.c"));
    assert!(FileType::is_suffix_match("testing.i"));
    assert!(FileType::is_suffix_match("testing.cpp"));
    assert!(FileType::is_suffix_match("testing.c++m"));
    assert!(FileType::is_suffix_match("testing.cppm"));
    assert!(FileType::is_suffix_match("testing.cc"));
    assert!(FileType::is_suffix_match("testing.ccm"));
    assert!(FileType::is_suffix_match("testing.cxx"));
    assert!(FileType::is_suffix_match("testing.cxxm"));
    assert!(FileType::is_suffix_match("testing.zip"));
    assert!(FileType::is_suffix_match("testing.js.map"));
    assert!(FileType::is_suffix_match("testing.docx.zip"));
    assert!(FileType::is_suffix_match("testing.tar.gz"));
    assert!(FileType::is_suffix_match(".pdf"));
    assert!(FileType::is_suffix_match("testing.PDF"));
    assert!(FileType::is_suffix_match("testing.Pdf"));
    assert!(FileType::is_suffix_match("testing.DOCX"));
    assert!(FileType::is_suffix_match("testing.MD"));
    assert!(FileType::is_suffix_match("testing.TAR.GZ"));
}

#[test]
fn test_is_suffix_match_false() {
    assert!(!FileType::is_suffix_match("testing.cp"));
    assert!(!FileType::is_suffix_match("testing.cpm"));
    assert!(!FileType::is_suffix_match("testing."));
    assert!(!FileType::is_suffix_match(".testing"));
}

#[test]
fn test_split_suffix_match() {
    assert_eq!(FileType::split_suffix_match("testing"), None);
    assert_eq!(FileType::split_suffix_match("testing."), None);
    assert_eq!(FileType::split_suffix_match(".testing"), None);
    assert_eq!(
        FileType::split_suffix_match("testing.docx"),
        Some(("testing", "docx"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.pdf"),
        Some(("testing", "pdf"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.md"),
        Some(("testing", "md"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.canvas"),
        Some(("testing", "canvas"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.coffee"),
        Some(("testing", "coffee"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.cson"),
        Some(("testing", "cson"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.iced"),
        Some(("testing", "iced"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.c"),
        Some(("testing", "c"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.i"),
        Some(("testing", "i"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.1.5.0.tar.gz"),
        Some(("testing.1.5.0", "tar.gz"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.PDF"),
        Some(("testing", "PDF"))
    );
    assert_eq!(
        FileType::split_suffix_match("testing.Docx"),
        Some(("testing", "Docx"))
    );
    assert_eq!(
        FileType::split_suffix_match("REPORT.MD"),
        Some(("REPORT", "MD"))
    );
}

#[test]
fn test_split_suffix_match_office_files() {
    for (file_name, expected) in [
        ("Budget.xlsm", Some(("Budget", "xlsm"))),
        ("Old Memo.doc", Some(("Old Memo", "doc"))),
        ("OLD MEMO.DOC", Some(("OLD MEMO", "DOC"))),
        ("Deck.ppt", Some(("Deck", "ppt"))),
        ("Ledger.xls", Some(("Ledger", "xls"))),
        ("notes.mdoc", Some(("notes", "mdoc"))),
    ] {
        assert_eq!(
            FileType::split_suffix_match(file_name),
            expected,
            "{file_name}"
        );
    }
}

#[test]
fn design_files_are_editable_documents_not_images() {
    for file_type in [FileType::Psd, FileType::Psb, FileType::Ai, FileType::Fig] {
        assert!(!file_type.is_image(), "{file_type}");
        assert!(file_type.is_editable(), "{file_type}");
        assert!(!file_type.is_text_content(), "{file_type}");
        assert!(!ContentType::from(file_type).is_image(), "{file_type}");
    }
    assert!(ContentType::Png.is_image());
    assert_eq!(
        FileType::split_suffix_match("Poster.final.psd"),
        Some(("Poster.final", "psd"))
    );
    assert_eq!(
        FileType::split_suffix_match("billboard.PSB"),
        Some(("billboard", "PSB"))
    );
}

#[test]
fn simple_save_refuses_files_saved_through_save_document() {
    assert_eq!(
        check_simple_save(FileType::Docx),
        Err(SimpleSaveRefusal::SavedThroughSaveDocument(FileType::Docx))
    );
    assert_eq!(
        check_simple_save(FileType::Pdf),
        Err(SimpleSaveRefusal::SavedThroughSaveDocument(FileType::Pdf))
    );
}

#[test]
fn simple_save_refuses_images() {
    assert_eq!(
        check_simple_save(FileType::Png),
        Err(SimpleSaveRefusal::Image)
    );
}

#[test]
fn simple_save_accepts_files_saved_whole() {
    for file_type in [FileType::Pptx, FileType::Md, FileType::Psd, FileType::Fig] {
        assert_eq!(check_simple_save(file_type), Ok(()), "{file_type:?}");
    }
}
