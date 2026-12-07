use super::*;

const UPLOAD_KEY: &str = "macro%7Cuser%40example.com/doc-1/42.docx";
const TRACE_ID: &str = "4bf92f3577b34da6a3ce929d0e0e4736";

#[test]
fn an_upload_key_names_the_upload() {
    let parts = DocumentKeyParts::from_s3_key(UPLOAD_KEY).unwrap();

    assert_eq!(parts.document_id, "doc-1");
    assert_eq!(parts.document_bom_id, 42);
    assert_eq!(parts.object, StagedObject::Upload);
    assert_eq!(parts.to_key(), "macro|user@example.com/doc-1/42.docx");
}

#[test]
fn an_upgraded_key_carries_the_requesting_trace() {
    let parts = DocumentKeyParts::from_s3_key(&format!(
        "macro%7Cuser%40example.com/doc-1/42.upgraded.{TRACE_ID}.docx"
    ))
    .unwrap();

    assert_eq!(
        parts.object,
        StagedObject::Upgraded {
            upstream_trace_id: Some(TRACE_ID.to_string())
        }
    );
}

#[test]
fn an_invalid_owner_is_not_quoted_in_the_error() {
    let error = DocumentKeyParts::from_s3_key("someone%40example.com/doc-1/42.docx").unwrap_err();

    assert!(!format!("{error:?}").contains("someone"), "{error:?}");
}
