use serde_json::json;
use sqlx::{Pool, Postgres};

use super::*;

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

/// An S3 client with no credentials: every call it makes fails, without
/// reaching AWS.
fn s3() -> s3_client::S3 {
    let config = aws_sdk_s3::Config::builder()
        .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
        .region(aws_sdk_s3::config::Region::new("us-east-1"))
        .build();
    s3_client::S3::new(aws_sdk_s3::Client::from_conf(config))
}

fn sqs() -> sqs_client::SQS {
    let config = aws_sdk_sqs::Config::builder()
        .behavior_version(aws_sdk_sqs::config::BehaviorVersion::latest())
        .region(aws_sdk_sqs::config::Region::new("us-east-1"))
        .build();
    sqs_client::SQS::new(aws_sdk_sqs::Client::from_conf(config))
        .convert_queue("https://sqs.us-east-1.amazonaws.com/0/convert")
}

#[test]
fn a_request_names_one_to_a_hundred_distinct_documents() {
    let parse = |body: serde_json::Value| serde_json::from_value::<DocxBackfillRequest>(body);

    assert!(parse(json!({ "document_ids": [] })).is_err());
    assert!(parse(json!({})).is_err());

    let hundred: Vec<String> = (0..MAX_DOCUMENT_IDS).map(|i| format!("doc-{i}")).collect();
    assert_eq!(
        parse(json!({ "document_ids": hundred }))
            .expect("100 ids")
            .document_ids
            .len(),
        MAX_DOCUMENT_IDS
    );

    let too_many: Vec<String> = (0..=MAX_DOCUMENT_IDS).map(|i| format!("doc-{i}")).collect();
    assert!(parse(json!({ "document_ids": too_many })).is_err());

    assert_eq!(
        parse(json!({ "document_ids": ["b", "a", "b"] }))
            .expect("a repeated id")
            .document_ids,
        ["b", "a"]
    );
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("docx_files"))
)]
async fn a_backfill_by_id_reaches_only_the_named_docx_files(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let request = DocxBackfillRequest {
        document_ids: ids(&[
            "docx-b",
            "docx-a",
            "docx-trashed",
            "docx-not-uploaded",
            "pdf-named",
            "docx-no-bom",
            "missing",
        ]),
    };

    let summary = backfill_document_ids(&pool, &s3(), &sqs(), "document-storage", &request).await?;

    // The S3 client fails every call, so each document the backfill reaches
    // fails at its converted-PDF check; docx-not-named is never reached.
    assert_eq!(
        summary,
        DocxBackfillSummary {
            enqueued: vec![],
            skipped: vec![],
            failed: ids(&["docx-a", "docx-b"]),
            not_found: ids(&[
                "docx-trashed",
                "docx-not-uploaded",
                "pdf-named",
                "docx-no-bom",
                "missing",
            ]),
        }
    );
    Ok(())
}
