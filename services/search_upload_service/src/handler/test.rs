use super::*;

const PREFIX: &str = "macro|someone@example.com/01a0914f-1fde-7873-80ba-6eef315d3b50";

fn key(key: &str) -> DocumentKey {
    DocumentKey::from_s3_key(key).expect("test key parses")
}

#[test]
fn a_document_version_or_converted_pdf_is_content() {
    assert!(is_content_upload(&key(&format!("{PREFIX}/789"))));
    assert!(is_content_upload(&key(&format!("{PREFIX}/converted.pdf"))));
}

#[test]
fn a_kept_word_original_is_not_content() {
    assert!(!is_content_upload(&key(&format!("{PREFIX}/original.docx"))));
}

#[test]
fn intermediates_are_not_content() {
    assert!(!is_content_upload(&key(&format!("{PREFIX}/upgraded.docx"))));
    assert!(!is_content_upload(&key(
        "temp_files/01a0914f-1fde-7873-80ba-6eef315d3b50.docx"
    )));
}
