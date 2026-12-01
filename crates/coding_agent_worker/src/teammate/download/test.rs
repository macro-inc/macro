use sha2::{Digest as _, Sha256};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

const ARCHIVE: &[u8] = b"a docker save archive, as far as this test can tell";

fn compressed() -> Vec<u8> {
    ruzstd::encoding::compress_to_vec(ARCHIVE, ruzstd::encoding::CompressionLevel::Fastest)
}

fn release(url: String, sha256: String) -> TeammateImage {
    TeammateImage {
        version: "1.4.0".to_owned(),
        url,
        sha256,
        image_id: format!("sha256:{}", "a".repeat(64)),
    }
}

async fn serving(body: Vec<u8>, status: u16) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/image.tar.zst"))
        .respond_with(ResponseTemplate::new(status).set_body_bytes(body))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn a_release_whose_digest_matches_is_decompressed_ready_to_load() {
    let body = compressed();
    let digest = hex::encode(Sha256::digest(&body));
    let server = serving(body, 200).await;
    let directory = tempfile::tempdir().unwrap();

    let archive = download(
        &release(format!("{}/image.tar.zst", server.uri()), digest.clone()),
        directory.path(),
    )
    .await
    .unwrap();

    assert_eq!(std::fs::read(&archive).unwrap(), ARCHIVE);
    // Only the archive to load is left, named for this download alone.
    let left: Vec<_> = std::fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(left, vec![archive.clone()]);
    let name = archive.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        name.starts_with(&digest) && name.ends_with(".tar"),
        "{name}"
    );
}

#[tokio::test]
async fn an_archive_whose_digest_differs_is_refused_and_removed() {
    let server = serving(compressed(), 200).await;
    let directory = tempfile::tempdir().unwrap();

    let refused = download(
        &release(format!("{}/image.tar.zst", server.uri()), "0".repeat(64)),
        directory.path(),
    )
    .await;

    assert!(matches!(refused, Err(FetchError::DigestMismatch)));
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn a_failed_download_is_unavailable_and_never_names_its_url() {
    let server = serving(Vec::new(), 403).await;
    let directory = tempfile::tempdir().unwrap();
    let url = format!("{}/image.tar.zst?X-Amz-Signature=secret", server.uri());

    let refused = download(&release(url, "0".repeat(64)), directory.path()).await;

    let Err(FetchError::Unavailable(reason)) = refused else {
        panic!("expected unavailable, got {refused:?}");
    };
    assert!(!reason.contains("X-Amz-Signature"));
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn a_digest_that_isnt_hex_is_refused_before_anything_is_written() {
    let directory = tempfile::tempdir().unwrap();

    let refused = download(
        &release(
            "https://images.example/a.tar.zst".to_owned(),
            "../../etc".to_owned(),
        ),
        directory.path(),
    )
    .await;

    assert!(matches!(refused, Err(FetchError::Unavailable(_))));
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}
