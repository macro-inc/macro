//! The adapter against a stand-in S3 that answers ListObjectsV2 in pages and
//! GetObject per key.

use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::domain::runtime_release::parse_version;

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

#[tokio::test]
async fn presigns_a_bundle_download_the_guest_accepts() {
    let config = aws_sdk_s3::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .credentials_provider(Credentials::new("test", "test", None, None, "test"))
        .build();
    let catalog =
        S3RuntimeReleaseCatalog::from_client(Client::from_conf(config), "teammate-runtime");
    let release = read_release(
        &parse_version("1.1.0").unwrap(),
        record("1.1.0", 1).as_bytes(),
    )
    .unwrap();

    let url = catalog
        .bundle_url(&release, std::time::Duration::from_secs(2 * 60 * 60))
        .await
        .unwrap();

    assert!(url.starts_with(&format!(
        "https://teammate-runtime.s3.us-east-1.amazonaws.com/agent-runtime-bundles/{SHA}/runtime.tar.zst?"
    )));
    assert!(url.contains("X-Amz-Expires=7200"));
    let bundle = crate::domain::runtime_update::RuntimeBundle {
        version: SHA.to_owned(),
        digest: DIGEST.to_owned(),
        url,
        kind: Default::default(),
    };
    assert!(bundle.valid());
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

const IMAGE_RECORD: &str = r#"{"version":"1.4.2","sourceSha":"4f5c7d69c7fc685164701f4ec0a0b9b1768430a6","drvPath":"/nix/store/aaaaaaaa-macro-box-firecracker.drv","runtimeVersion":"2.3.0","files":[{"name":"vmlinux","sha256":"2222222222222222222222222222222222222222222222222222222222222222","bytes":2},{"name":"rootfs.ext4","sha256":"1111111111111111111111111111111111111111111111111111111111111111","bytes":3},{"name":"boot_args","sha256":"3333333333333333333333333333333333333333333333333333333333333333","bytes":1}]}"#;

#[tokio::test]
async fn lists_and_reads_image_releases_beside_the_runtime_catalog() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/{BUCKET}/")))
        .and(query_param("list-type", "2"))
        .and(query_param("prefix", IMAGE_RELEASES_PREFIX))
        .respond_with(listing(
            &[
                "firecracker-images/releases/1.4.2.json",
                "firecracker-images/releases/1.10.0.json",
            ],
            None,
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/{BUCKET}/firecracker-images/releases/1.4.2.json"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_string(IMAGE_RECORD))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/{BUCKET}/firecracker-images/releases/1.10.0.json"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
        .mount(&server)
        .await;
    let catalog = catalog(&server);

    let versions = catalog.list_image_versions().await.unwrap();
    assert_eq!(
        versions,
        vec![
            parse_version("1.4.2").unwrap(),
            parse_version("1.10.0").unwrap()
        ]
    );
    // 1.10.0's record is malformed, so the newest of runtime major 2 is 1.4.2.
    let newest = catalog
        .newest_image_for_runtime_major(2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(newest.image().as_str(), "macro-box/1.4.2");
    assert!(
        catalog
            .newest_image_for_runtime_major(3)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn presigns_each_image_file_for_the_host() {
    let config = aws_sdk_s3::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .credentials_provider(Credentials::new("test", "test", None, None, "test"))
        .build();
    let catalog =
        S3RuntimeReleaseCatalog::from_client(Client::from_conf(config), "teammate-runtime");
    let version = parse_version("1.4.2").unwrap();
    let release = read_image_release(&version, IMAGE_RECORD.as_bytes()).unwrap();

    let sources = catalog
        .image_sources(&release, std::time::Duration::from_secs(60 * 60))
        .await
        .unwrap();

    assert_eq!(sources.len(), 3);
    for source in &sources {
        assert!(source.url.expose().starts_with(&format!(
            "https://teammate-runtime.s3.us-east-1.amazonaws.com/firecracker-images/macro-box/1.4.2/{}-{}.zst?",
            source.file.sha256.as_str(),
            source.file.name
        )));
        assert!(source.url.expose().contains("X-Amz-Expires=3600"));
    }
}
