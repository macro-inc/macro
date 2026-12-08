//! The adapter against a stand-in S3 that answers ListObjectsV2 in pages and
//! GetObject per key.

use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use hosted_runtimes_core::runtime_release::parse_version;

const BUCKET: &str = "release-bucket";
const SHA: &str = "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6";
const DIGEST: &str = "0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c";

fn catalog(server: &MockServer) -> S3RuntimeReleaseCatalog {
    let config = aws_sdk_s3::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .endpoint_url(server.uri())
        .force_path_style(true)
        .credentials_provider(Credentials::new("test", "test", None, None, "test"))
        .build();
    S3RuntimeReleaseCatalog::from_client(Client::from_conf(config), BUCKET)
}

fn listing(keys: &[&str], next: Option<&str>) -> ResponseTemplate {
    let contents: String = keys
        .iter()
        .map(|key| format!("<Contents><Key>{key}</Key><Size>10</Size></Contents>"))
        .collect();
    let truncated = next.map_or(String::from("<IsTruncated>false</IsTruncated>"), |token| {
        format!(
            "<IsTruncated>true</IsTruncated><NextContinuationToken>{token}</NextContinuationToken>"
        )
    });
    ResponseTemplate::new(200).set_body_raw(
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Name>{BUCKET}</Name><Prefix>{RELEASES_PREFIX}</Prefix><KeyCount>{}</KeyCount><MaxKeys>1000</MaxKeys>{truncated}{contents}</ListBucketResult>"#,
            keys.len()
        ),
        "application/xml",
    )
}

fn record(version: &str, major: u64) -> String {
    serde_json::json!({
        "version": version, "sourceSha": SHA, "digest": DIGEST,
        "muppetApi": 5, "major": major, "drvPath": "/nix/store/aaaaaaaa-macro-agent-runtime-0.0.0.drv", "packages": {},
    })
    .to_string()
}

async fn serve_record(server: &MockServer, version: &str, body: String) {
    Mock::given(method("GET"))
        .and(path(format!("/{BUCKET}/{RELEASES_PREFIX}{version}.json")))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
        .mount(server)
        .await;
}

async fn serve_missing(server: &MockServer) {
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404).set_body_raw(
            r#"<?xml version="1.0" encoding="UTF-8"?><Error><Code>NoSuchKey</Code><Message>The specified key does not exist.</Message></Error>"#,
            "application/xml",
        ))
        .with_priority(10)
        .mount(server)
        .await;
}

#[tokio::test]
async fn lists_every_page_and_picks_the_newest_by_semver() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/{BUCKET}/")))
        .and(query_param("list-type", "2"))
        .and(query_param("continuation-token", "page-2"))
        .respond_with(listing(
            &[
                "agent-runtime-bundles/releases/0.10.0.json",
                "agent-runtime-bundles/releases/notes.txt",
            ],
            None,
        ))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/{BUCKET}/")))
        .and(query_param("list-type", "2"))
        .and(query_param("prefix", RELEASES_PREFIX))
        .respond_with(listing(
            &[
                "agent-runtime-bundles/releases/0.2.0.json",
                "agent-runtime-bundles/releases/0.9.0.json",
            ],
            Some("page-2"),
        ))
        .with_priority(2)
        .mount(&server)
        .await;
    serve_record(&server, "0.10.0", record("0.10.0", 0)).await;
    serve_missing(&server).await;

    let catalog = catalog(&server);
    let versions = catalog.list_versions().await.expect("versions");
    let expected: Vec<Version> = ["0.2.0", "0.9.0", "0.10.0"]
        .into_iter()
        .map(|text| parse_version(text).expect("version"))
        .collect();
    assert_eq!(versions, expected);

    let newest = catalog
        .newest_in_major(0)
        .await
        .expect("catalog")
        .expect("a release");
    assert_eq!(newest.version().to_string(), "0.10.0");
    assert_eq!(newest.source_sha(), SHA);
    assert_eq!(newest.digest(), DIGEST);
}

#[tokio::test]
async fn a_missing_record_is_none_and_a_malformed_one_is_refused() {
    let server = MockServer::start().await;
    serve_record(&server, "0.3.0", record("0.4.0", 0)).await;
    serve_missing(&server).await;
    let catalog = catalog(&server);

    let missing = parse_version("0.2.0").expect("version");
    assert!(catalog.get(&missing).await.expect("catalog").is_none());

    let malformed = parse_version("0.3.0").expect("version");
    let Err(RuntimeCatalogError::Malformed { source, .. }) = catalog.get(&malformed).await else {
        panic!("a record of another version is malformed");
    };
    assert!(matches!(*source, RuntimeReleaseError::WrongVersion { .. }));
}

#[tokio::test]
async fn a_refused_listing_is_unavailable() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(403).set_body_raw(
            r#"<?xml version="1.0" encoding="UTF-8"?><Error><Code>AccessDenied</Code><Message>Access Denied</Message></Error>"#,
            "application/xml",
        ))
        .mount(&server)
        .await;
    assert!(matches!(
        catalog(&server).list_versions().await,
        Err(RuntimeCatalogError::Unavailable(_))
    ));
}

#[tokio::test]
async fn an_oversized_record_is_refused_while_it_is_read() {
    let server = MockServer::start().await;
    serve_record(&server, "0.3.0", " ".repeat(MAX_RECORD_BYTES + 1)).await;
    let version = parse_version("0.3.0").expect("version");
    let Err(RuntimeCatalogError::Malformed { source, .. }) = catalog(&server).get(&version).await
    else {
        panic!("an oversized record is malformed");
    };
    assert!(matches!(*source, RuntimeReleaseError::TooLarge(_)));
}

/// What `client` presigns for release 1.1.0's bundle in `bucket`.
async fn presigned(
    client: Client,
    bucket: &str,
) -> hosted_runtimes_core::runtime_update::RuntimeBundle {
    let catalog = S3RuntimeReleaseCatalog::from_client(client, bucket);
    let release = read_release(
        &parse_version("1.1.0").unwrap(),
        record("1.1.0", 1).as_bytes(),
    )
    .unwrap();
    let url = catalog
        .bundle_url(&release, std::time::Duration::from_secs(2 * 60 * 60))
        .await
        .unwrap();
    assert!(url.contains("X-Amz-Expires=7200"));
    hosted_runtimes_core::runtime_update::RuntimeBundle {
        version: SHA.to_owned(),
        digest: DIGEST.to_owned(),
        url,
    }
}

fn origin(url: &str) -> hosted_runtimes_core::runtime_update::BundleOrigin {
    hosted_runtimes_core::runtime_update::BundleOrigin::new(url.parse().unwrap()).unwrap()
}

/// Dev and prod presign virtual-hosted URLs in us-east-1 (the process's
/// AWS config, `macro_aws_config`), which is the deployed
/// `TeammateRuntimeBucketUrl` for the deployed bucket, the origin the
/// guest accepts.
#[tokio::test]
async fn presigns_a_bundle_download_from_the_deployed_runtime_bucket() {
    use service_urls::TeammateRuntimeBucketUrl;
    let config = aws_sdk_s3::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .credentials_provider(Credentials::new("test", "test", None, None, "test"))
        .build();

    let bundle = presigned(Client::from_conf(config), "macro-nix-cache").await;

    assert!(bundle.url.starts_with(&format!(
        "https://macro-nix-cache.s3.us-east-1.amazonaws.com/agent-runtime-bundles/{SHA}/runtime.tar.zst?"
    )));
    assert!(bundle.valid(&origin(TeammateRuntimeBucketUrl::DEV)));
    assert!(bundle.valid(&origin(TeammateRuntimeBucketUrl::PROD)));
    assert!(!bundle.valid(&origin("http://localstack:4566/local-teammate-runtime")));
}

/// A local stack presigns against LocalStack path-style
/// (`macro_aws_config::s3_client` with `LOCAL_AWS_URL`), which is the
/// override `xtask_local` gives its `TeammateRuntimeBucketUrl`.
#[tokio::test]
async fn presigns_a_bundle_download_from_a_local_stacks_localstack() {
    let config = aws_sdk_s3::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .endpoint_url("http://localstack:4566")
        .force_path_style(true)
        .credentials_provider(Credentials::new("test", "test", None, None, "test"))
        .build();

    let bundle = presigned(Client::from_conf(config), "local-teammate-runtime").await;

    assert!(bundle.url.starts_with(&format!(
        "http://localstack:4566/local-teammate-runtime/agent-runtime-bundles/{SHA}/runtime.tar.zst?"
    )));
    assert!(bundle.valid(&origin("http://localstack:4566/local-teammate-runtime")));
    assert!(!bundle.valid(&origin("http://localstack:4566/another-bucket")));
    assert!(!bundle.valid(&origin(service_urls::TeammateRuntimeBucketUrl::PROD)));
}

#[tokio::test]
async fn a_record_denied_for_lack_of_listing_is_missing_only_if_unlisted() {
    // Listing is limited to the runtime's prefix, so S3 answers a missing
    // record with 403 rather than 404; a listing of the key settles it.
    let server = MockServer::start().await;
    let denied = || {
        ResponseTemplate::new(403).set_body_raw(
            r#"<?xml version="1.0" encoding="UTF-8"?><Error><Code>AccessDenied</Code><Message>Access Denied</Message></Error>"#,
            "application/xml",
        )
    };
    for version in ["0.2.0", "0.3.0"] {
        Mock::given(method("GET"))
            .and(path(format!("/{BUCKET}/{RELEASES_PREFIX}{version}.json")))
            .respond_with(denied())
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path(format!("/{BUCKET}/")))
        .and(query_param("list-type", "2"))
        .and(query_param(
            "prefix",
            format!("{RELEASES_PREFIX}0.2.0.json"),
        ))
        .respond_with(listing(&[], None))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/{BUCKET}/")))
        .and(query_param("list-type", "2"))
        .and(query_param(
            "prefix",
            format!("{RELEASES_PREFIX}0.3.0.json"),
        ))
        .respond_with(listing(&[&format!("{RELEASES_PREFIX}0.3.0.json")], None))
        .mount(&server)
        .await;
    let catalog = catalog(&server);

    let missing = parse_version("0.2.0").expect("version");
    assert!(catalog.get(&missing).await.expect("catalog").is_none());

    // Listed but denied: a real denial, not a missing record.
    let denied_record = parse_version("0.3.0").expect("version");
    assert!(matches!(
        catalog.get(&denied_record).await,
        Err(RuntimeCatalogError::Unavailable(_))
    ));
}
