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
fn the_upgrade_of_an_upload_parses_back_as_its_output() {
    let upload = DocumentKeyParts::from_s3_key(UPLOAD_KEY).unwrap();

    for upstream_trace_id in [Some(TRACE_ID.to_string()), None] {
        let upgraded = upload.upgraded(upstream_trace_id.clone());
        let event_key = upgraded.to_key().replace('|', "%7C").replace('@', "%40");
        let parsed = DocumentKeyParts::from_s3_key(&event_key).unwrap();

        assert_eq!(parsed, upgraded);
        assert_eq!(parsed.object, StagedObject::Upgraded { upstream_trace_id });
        assert_eq!(parsed.document_bom_id, 42);
        assert_eq!(parsed.to_key(), upgraded.to_key());
    }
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
