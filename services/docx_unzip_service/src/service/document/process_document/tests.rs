use aws_sdk_s3::config::http::HttpResponse;
use aws_sdk_s3::error::{ErrorMetadata, SdkError};
use aws_sdk_s3::operation::get_object::GetObjectError;
use aws_sdk_s3::primitives::SdkBody;
use shared_types::document::FileType;

use super::{convert_message, s3_failure, upgrade_message};
use crate::models::{DocumentKeyParts, StagedObject};

const TRACE_ID: &str = "4bf92f3577b34da6a3ce929d0e0e4736";

#[test]
fn a_tracked_upload_reports_to_its_job() {
    let parts = DocumentKeyParts::from_s3_key("macro%7Cuser%40example.com/doc-1/42.docx").unwrap();

    let message = convert_message(
        Some("upload-job".to_string()),
        "docx-upload",
        &parts,
        "doc-storage",
    );

    assert_eq!(message.job_id, "upload-job");
    assert!(message.notify_job);
    assert_eq!(message.from_bucket, "docx-upload");
    assert_eq!(message.from_key, "macro|user@example.com/doc-1/42.docx");
    assert_eq!(message.to_bucket, "doc-storage");
    assert_eq!(message.to_key, "macro|user@example.com/doc-1/converted.pdf");
}

#[test]
fn an_upload_without_a_job_converts_without_job_updates() {
    let parts = DocumentKeyParts::from_s3_key("macro%7Cuser%40example.com/doc-1/42.docx").unwrap();

    let first = convert_message(None, "docx-upload", &parts, "doc-storage");
    let second = convert_message(None, "docx-upload", &parts, "doc-storage");

    assert!(!first.notify_job);
    assert_ne!(first.job_id, second.job_id);
    assert_eq!(first.to_key, "macro|user@example.com/doc-1/converted.pdf");
}

#[test]
fn a_legacy_word_upload_is_upgraded_beside_itself_without_job_updates() {
    let parts = DocumentKeyParts::from_s3_key("macro%7Cuser%40example.com/doc-1/42.docx").unwrap();

    let message = upgrade_message("docx-upload", &parts, Some(TRACE_ID.to_string()));

    assert_eq!(message.from_bucket, "docx-upload");
    assert_eq!(message.from_key, "macro|user@example.com/doc-1/42.docx");
    assert_eq!(message.to_bucket, "docx-upload");
    assert_eq!(
        message.to_key,
        format!("macro|user@example.com/doc-1/42.upgraded.{TRACE_ID}.docx")
    );
    assert_eq!(message.from_file_type, Some(FileType::Doc));
    assert_eq!(message.to_file_type, Some(FileType::Docx));
    assert!(!message.notify_job);
}

/// The upgrade's output must come back as the upgrade's output, never as an
/// upload: only then does the unzip step refuse to upgrade it again.
#[test]
fn the_upgrade_output_is_never_read_as_an_upload() {
    let parts = DocumentKeyParts::from_s3_key("macro%7Cuser%40example.com/doc-1/42.docx").unwrap();

    for trace_id in [Some(TRACE_ID.to_string()), None] {
        let message = upgrade_message("docx-upload", &parts, trace_id.clone());
        let event_key = message.to_key.replace('|', "%7C").replace('@', "%40");

        assert_eq!(
            DocumentKeyParts::from_s3_key(&event_key).unwrap().object,
            StagedObject::Upgraded {
                upstream_trace_id: trace_id
            }
        );
    }
}

/// S3 refuses access with the object's ARN in its message, and the key in the
/// ARN carries the owner's email address.
#[test]
fn a_refused_read_is_reported_without_the_key() {
    let key = "macro|someone@example.com/doc-1/42.docx";
    let refused = SdkError::service_error(
        GetObjectError::generic(
            ErrorMetadata::builder()
                .code("AccessDenied")
                .message(format!(
                    "not authorized to perform s3:GetObject on arn:aws:s3:::docx-upload/{key}"
                ))
                .build(),
        ),
        HttpResponse::new(403.try_into().unwrap(), SdkBody::empty()),
    );
    let error = anyhow::Error::new(refused).context(format!("could not get item {key}"));

    let reported = format!("{:?}", s3_failure("unable to retrieve the upload", &error));

    assert!(reported.contains("AccessDenied"), "{reported}");
    assert!(!reported.contains("someone"), "{reported}");
}
