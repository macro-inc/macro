use std::io::{Cursor, Write};

use super::*;

const WORD_FIXTURE: &str = "fixtures/documents/simple_test.docx";

/// `simple_test.docx` encrypted with a password by msoffcrypto-tool.
const PASSWORD_PROTECTED_FIXTURE: &str = "fixtures/documents/password_protected.docx";

/// A Word 97 file (`.doc`), as convert_service's legacy fixtures have it.
const LEGACY_WORD_FIXTURE: &str = "fixtures/documents/legacy_word.doc";

fn word_fixture() -> Vec<u8> {
    std::fs::read(WORD_FIXTURE).expect("the Word fixture is readable")
}

fn compound_file(streams: &[&str]) -> Vec<u8> {
    let streams: Vec<(&str, &[u8])> = streams
        .iter()
        .map(|stream| (*stream, b"stream content".as_slice()))
        .collect();
    compound_file_of_bytes(&streams)
}

fn compound_file_of_bytes(streams: &[(&str, &[u8])]) -> Vec<u8> {
    let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    for (stream, content) in streams {
        file.create_stream(stream)
            .unwrap()
            .write_all(content)
            .unwrap();
    }
    file.flush().unwrap();
    file.into_inner().into_inner()
}

/// A Word 97 file whose File Information Block has `flags` at bytes 10 and 11.
fn legacy_word_file(flags: u16) -> Vec<u8> {
    legacy_word_file_with_ident(WORD_FIB_IDENTS[0], flags)
}

fn legacy_word_file_with_ident(ident: u16, flags: u16) -> Vec<u8> {
    let mut fib = vec![0; 32];
    fib[..2].copy_from_slice(&ident.to_le_bytes());
    fib[10..12].copy_from_slice(&flags.to_le_bytes());
    compound_file_of_bytes(&[("/WordDocument", &fib), ("/1Table", b"table")])
}

fn zip_archive(entries: &[(&str, &str)]) -> Vec<u8> {
    let entries: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(path, content)| (*path, content.as_bytes()))
        .collect();
    zip_of_bytes(&entries)
}

fn zip_of_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, content) in entries {
        zip.start_file::<_, ()>(*path, zip::write::FileOptions::default())
            .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn content_types(main_part: &str, main_content_type: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/{main_part}" ContentType="{main_content_type}"/></Types>"#
    )
}

fn failure(upload: Upload) -> Option<DocumentContentFailure> {
    match upload {
        Upload::Unreadable(failure) => Some(failure),
        Upload::Word(_) | Upload::LegacyWord | Upload::WithoutParts => None,
    }
}

#[test]
fn a_word_document_is_read_into_its_parts() {
    let Upload::Word(parts) = read_upload(&word_fixture()) else {
        panic!("the fixture is a Word document");
    };
    assert_eq!(parts.len(), 9);
}

#[test]
fn a_word_document_whose_main_part_has_another_name_is_still_word() {
    let bytes = zip_archive(&[
        (
            "[Content_Types].xml",
            &content_types(
                "word/document2.xml",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
            ),
        ),
        ("word/document2.xml", "<w:document/>"),
    ]);
    assert!(matches!(read_upload(&bytes), Upload::Word(_)));
}

#[test]
fn a_word_document_with_utf16_content_types_is_still_word() {
    let declaration = content_types(
        "word/document.xml",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
    )
    .replace("UTF-8", "UTF-16");
    let little_endian = [0xFF, 0xFE]
        .into_iter()
        .chain(declaration.encode_utf16().flat_map(u16::to_le_bytes))
        .collect::<Vec<u8>>();
    let big_endian = [0xFE, 0xFF]
        .into_iter()
        .chain(declaration.encode_utf16().flat_map(u16::to_be_bytes))
        .collect::<Vec<u8>>();
    for encoded in [little_endian, big_endian] {
        let bytes = zip_of_bytes(&[
            ("[Content_Types].xml", &encoded),
            ("word/document.xml", b"<w:document/>"),
        ]);
        assert!(matches!(read_upload(&bytes), Upload::Word(_)));
    }
}

#[test]
fn a_password_protected_document_is_unreadable() {
    let bytes =
        std::fs::read(PASSWORD_PROTECTED_FIXTURE).expect("the encrypted fixture is readable");
    assert_eq!(
        failure(read_upload(&bytes)),
        Some(DocumentContentFailure::PasswordProtected)
    );
}

#[test]
fn a_compound_file_with_the_encryption_streams_is_password_protected() {
    let bytes = compound_file(&["/EncryptionInfo", "/EncryptedPackage"]);
    assert_eq!(
        failure(read_upload(&bytes)),
        Some(DocumentContentFailure::PasswordProtected)
    );
}

#[test]
fn a_legacy_word_file_under_a_docx_name_is_upgraded() {
    let bytes = std::fs::read(LEGACY_WORD_FIXTURE).expect("the legacy Word fixture is readable");
    assert!(matches!(read_upload(&bytes), Upload::LegacyWord));
    assert!(matches!(
        read_upload(&legacy_word_file(0)),
        Upload::LegacyWord
    ));
}

#[test]
fn a_legacy_word_file_the_upgrade_has_to_read_is_upgraded() {
    for bytes in [
        compound_file(&["/WordDocument", "/1Table"]),
        compound_file_of_bytes(&[("/WordDocument", &[]), ("/1Table", b"table")]),
    ] {
        assert!(matches!(read_upload(&bytes), Upload::LegacyWord));
    }
}

#[test]
fn a_password_protected_legacy_word_file_is_unreadable() {
    for ident in WORD_FIB_IDENTS {
        assert_eq!(
            failure(read_upload(&legacy_word_file_with_ident(
                ident,
                WORD_FIB_ENCRYPTED
            ))),
            Some(DocumentContentFailure::PasswordProtected)
        );
    }
}

#[test]
fn legacy_excel_and_powerpoint_files_under_a_docx_name_have_no_parts() {
    for stream in ["/Workbook", "/PowerPoint Document"] {
        assert!(matches!(
            read_upload(&compound_file(&[stream])),
            Upload::WithoutParts
        ));
    }
}

#[test]
fn a_compound_file_that_does_not_open_is_damaged() {
    let mut bytes = COMPOUND_FILE_SIGNATURE.to_vec();
    bytes.extend_from_slice(&[0; 64]);
    assert_eq!(
        failure(read_upload(&bytes)),
        Some(DocumentContentFailure::Damaged)
    );
}

#[test]
fn a_truncated_word_document_is_damaged() {
    let mut bytes = word_fixture();
    bytes.truncate(bytes.len() / 2);
    assert_eq!(
        failure(read_upload(&bytes)),
        Some(DocumentContentFailure::Damaged)
    );
}

#[test]
fn a_word_document_with_corrupted_content_is_damaged() {
    let mut bytes = word_fixture();
    let middle = bytes.len() / 2;
    for byte in &mut bytes[middle..middle + 64] {
        *byte = !*byte;
    }
    assert_eq!(
        failure(read_upload(&bytes)),
        Some(DocumentContentFailure::Damaged)
    );
}

#[test]
fn a_spreadsheet_under_a_docx_name_has_no_parts() {
    let bytes = zip_archive(&[
        (
            "[Content_Types].xml",
            &format!(
                "{}{}",
                content_types(
                    "xl/workbook.xml",
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
                ),
                r#"<Default Extension="docx" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document"/>"#,
            ),
        ),
        ("xl/workbook.xml", "<workbook/>"),
    ]);
    assert!(matches!(read_upload(&bytes), Upload::WithoutParts));
}

#[test]
fn a_zip_without_content_types_has_no_parts() {
    let bytes = zip_archive(&[("notes.txt", "hello")]);
    assert!(matches!(read_upload(&bytes), Upload::WithoutParts));
}

#[test]
fn other_files_under_a_docx_name_have_no_parts() {
    for bytes in [
        b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec(),
        br"{\rtf1\ansi saved by a word processor\par}".to_vec(),
        b"<html><body>exported as Word</body></html>".to_vec(),
        b"plain text saved with a .docx name".to_vec(),
        Vec::new(),
    ] {
        assert!(matches!(read_upload(&bytes), Upload::WithoutParts));
    }
}

fn upgraded() -> StagedObject {
    StagedObject::Upgraded {
        upstream_trace_id: None,
    }
}

#[test]
fn an_upload_routes_by_what_it_is() {
    let legacy_word =
        std::fs::read(LEGACY_WORD_FIXTURE).expect("the legacy Word fixture is readable");
    let password_protected =
        std::fs::read(PASSWORD_PROTECTED_FIXTURE).expect("the encrypted fixture is readable");

    assert!(matches!(
        route(&StagedObject::Upload, read_upload(&word_fixture())),
        Route::Unzip(_)
    ));
    assert_eq!(
        route(&StagedObject::Upload, read_upload(&legacy_word)),
        Route::Upgrade
    );
    assert_eq!(
        route(
            &StagedObject::Upload,
            read_upload(&compound_file(&["/Workbook"]))
        ),
        Route::KeepOriginal
    );
    assert_eq!(
        route(&StagedObject::Upload, read_upload(&password_protected)),
        Route::Fail(DocumentContentFailure::PasswordProtected)
    );
}

#[test]
fn the_upgrade_output_that_is_a_word_document_is_unzipped() {
    assert!(matches!(
        route(&upgraded(), read_upload(&word_fixture())),
        Route::Unzip(_)
    ));
}

/// Only what was uploaded is kept as the original: the upgrade's output,
/// good or bad, never replaces it.
#[test]
fn only_an_upload_is_kept_as_the_original() {
    assert!(Route::Upgrade.keeps_original());
    assert!(Route::KeepOriginal.keeps_original());
    assert!(Route::Fail(DocumentContentFailure::Damaged).keeps_original());
    assert!(!Route::UpgradeFailed.keeps_original());
    assert!(!Route::Unzip(Vec::new()).keeps_original());
}

/// An upgrade that wrote anything but a Word document, even another legacy
/// Word file, fails instead of asking for another upgrade.
#[test]
fn the_upgrade_output_that_is_not_a_word_document_fails_without_another_upgrade() {
    let legacy_word =
        std::fs::read(LEGACY_WORD_FIXTURE).expect("the legacy Word fixture is readable");
    let mut truncated = word_fixture();
    truncated.truncate(truncated.len() / 2);
    for bytes in [
        legacy_word,
        legacy_word_file(WORD_FIB_ENCRYPTED),
        compound_file(&["/Workbook"]),
        truncated,
        zip_archive(&[("notes.txt", "hello")]),
        b"%PDF-1.7".to_vec(),
        Vec::new(),
    ] {
        assert_eq!(
            route(&upgraded(), read_upload(&bytes)),
            Route::UpgradeFailed
        );
    }
}
