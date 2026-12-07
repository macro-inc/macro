//! The adapter against a stand-in S3 that answers as the bucket answers CI's
//! key: 403 for a key it won't confirm, 412 for a create of a key that
//! exists.

use aws_sdk_s3::config::{BehaviorVersion, Credentials};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

const BUCKET: &str = "release-bucket";

fn bucket(server: &MockServer) -> S3ReleaseBucket {
    let config = aws_sdk_s3::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .endpoint_url(server.uri())
        .force_path_style(true)
        .credentials_provider(Credentials::new("test", "test", None, None, "test"))
        .build();
    S3ReleaseBucket::from_client(Client::from_conf(config), BUCKET)
}

fn s3_error(status: u16, code: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><Error><Code>{code}</Code><Message>no</Message></Error>"#
        ),
        "application/xml",
    )
}

fn sha() -> SourceSha {
    SourceSha::try_from("4f5c7d69c7fc685164701f4ec0a0b9b1768430a6".to_owned()).unwrap()
}

#[tokio::test]
async fn a_key_the_bucket_wont_confirm_is_missing() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/{BUCKET}/agent-runtime-bundles/releases/4.0.0.json"
        )))
        .respond_with(s3_error(403, "AccessDenied"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/{BUCKET}/agent-runtime-bundles/contracts/4.json"
        )))
        .respond_with(s3_error(404, "NoSuchKey"))
        .mount(&server)
        .await;
    let bucket = bucket(&server);

    assert!(
        bucket
            .release(&Version::new(4, 0, 0))
            .await
            .unwrap()
            .is_none()
    );
    assert!(bucket.contract(4).await.unwrap().is_none());
}

#[tokio::test]
async fn any_other_failure_fails() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(s3_error(500, "InternalError"))
        .mount(&server)
        .await;

    let error = bucket(&server).contract(4).await.unwrap_err();

    assert!(matches!(error, BucketError::Unavailable { .. }), "{error}");
}

#[tokio::test]
async fn a_create_is_conditional_and_a_taken_key_is_reported_not_overwritten() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path(format!(
            "/{BUCKET}/agent-runtime-bundles/releases/4.0.0.json"
        )))
        .and(header("if-none-match", "*"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path(format!(
            "/{BUCKET}/agent-runtime-bundles/releases/4.0.1.json"
        )))
        .and(header("if-none-match", "*"))
        .respond_with(s3_error(412, "PreconditionFailed"))
        .expect(1)
        .mount(&server)
        .await;
    let bucket = bucket(&server);

    assert_eq!(
        bucket
            .create(
                "agent-runtime-bundles/releases/4.0.0.json",
                ObjectBody::Bytes(b"{}".to_vec())
            )
            .await
            .unwrap(),
        Created::Created
    );
    assert_eq!(
        bucket
            .create(
                "agent-runtime-bundles/releases/4.0.1.json",
                ObjectBody::Bytes(b"{}".to_vec())
            )
            .await
            .unwrap(),
        Created::Exists
    );
}

#[tokio::test]
async fn an_archive_is_the_same_when_it_decompresses_to_the_same_tar() {
    let server = MockServer::start().await;
    let tar = b"a tar's bytes, long enough to compress: ".repeat(1000);
    let compressed =
        ruzstd::encoding::compress_to_vec(&tar[..], ruzstd::encoding::CompressionLevel::Fastest);
    Mock::given(method("GET"))
        .and(path(format!(
            "/{BUCKET}/agent-runtime-bundles/{}/runtime.tar.zst",
            sha()
        )))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(compressed.clone()))
        .mount(&server)
        .await;
    let bucket = bucket(&server);
    let dir = tempfile::tempdir().unwrap();
    let same = dir.path().join("same.tar");
    std::fs::write(&same, &tar).unwrap();
    let other = dir.path().join("other.tar");
    std::fs::write(&other, &tar[..tar.len() - 1]).unwrap();

    assert!(bucket.same_archive(&sha(), &same).await.unwrap());
    assert!(!bucket.same_archive(&sha(), &other).await.unwrap());
    // And the digest is the stored bytes'.
    assert_eq!(
        bucket
            .digest(&bundle_key(&sha(), "runtime.tar.zst"))
            .await
            .unwrap()
            .unwrap()
            .as_str(),
        hex::encode(Sha256::digest(&compressed))
    );
}
