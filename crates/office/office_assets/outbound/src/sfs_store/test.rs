use office_assets_core::{
    AssetPolicy, AsyncAssetBlobStore, OfficeAssetError, OfficeAssetOrchestrator,
};
use opc_core::{AssetStore, BlobRef, ContentType, Sha256Hex};

use crate::test_support::{FakeStaticFileServer, test_owner};

#[tokio::test]
async fn upload_and_download_roundtrip_over_http_sfs() {
    let server = FakeStaticFileServer::start().await;
    let store = server.store();
    let owner = test_owner();
    let png_ct = ContentType::parse("image/png").expect("valid");
    let payload = b"\x89PNG\r\n\x1a\nhello-static-file".to_vec();

    let blob_ref = store
        .put_blob(&owner, "office-asset-test.png", &png_ct, payload.clone())
        .await
        .expect("upload blob");

    assert_eq!(blob_ref.as_str(), "sfs:sfs-blob-1");
    assert_eq!(server.reserve_calls(), 1);
    assert_eq!(server.upload_calls(), 1);

    let reserves = server.recorded_reserves();
    assert_eq!(reserves.len(), 1);
    assert_eq!(reserves[0].file_name, "office-asset-test.png");
    assert_eq!(reserves[0].content_type.as_deref(), Some("image/png"));
    assert_eq!(
        reserves[0].owner_id.as_deref(),
        Some("macro|user@example.com")
    );

    let fetched = store
        .get_blob(&blob_ref, 1024)
        .await
        .expect("download blob");
    assert_eq!(fetched, payload);
    assert_eq!(server.download_calls(), 1);
}

#[tokio::test]
async fn get_blob_classifies_not_found_and_too_large() {
    let server = FakeStaticFileServer::start().await;
    let store = server.store();
    let owner = test_owner();
    let png_ct = ContentType::parse("image/png").expect("valid");

    let missing = BlobRef::from_id("does-not-exist").expect("valid");
    let err = store
        .get_blob(&missing, 1024)
        .await
        .expect_err("missing file must return NotFound");
    assert!(matches!(err, OfficeAssetError::NotFound(ref r) if r == &missing));

    let blob_ref = store
        .put_blob(&owner, "office-asset-big.png", &png_ct, vec![7_u8; 64])
        .await
        .expect("upload");

    let err = store
        .get_blob(&blob_ref, 32)
        .await
        .expect_err("oversized file must return TooLarge");
    assert!(matches!(err, OfficeAssetError::TooLarge { limit: 32, .. }));
}

#[tokio::test]
async fn put_blob_rejects_invalid_sfs_blob_id() {
    let server = FakeStaticFileServer::start().await;
    server.force_next_id("../escape");
    let store = server.store();
    let owner = test_owner();
    let png_ct = ContentType::parse("image/png").expect("valid");

    let err = store
        .put_blob(&owner, "office-asset.png", &png_ct, b"bytes".to_vec())
        .await
        .expect_err("traversal id from SFS must fail closed");
    assert!(matches!(err, OfficeAssetError::InvalidBlobRef(_)));
}

#[tokio::test]
async fn orchestrator_over_sfs_deduplicates_uploads_and_detects_tampering() {
    let server = FakeStaticFileServer::start().await;
    let store = server.store();
    let orchestrator = OfficeAssetOrchestrator::with_policy(
        store,
        AssetPolicy::new(1024, 4096, 4).expect("policy"),
    );
    let owner = test_owner();
    let png_ct = ContentType::parse("image/png").expect("valid");
    let image_bytes = b"\x89PNG\r\n\x1a\ndedup-check".to_vec();

    let mut staged = orchestrator
        .stage_blobs(
            &owner,
            vec![
                (
                    Some("/ppt/media/image1.png".to_owned()),
                    png_ct.clone(),
                    image_bytes.clone(),
                ),
                (
                    Some("/ppt/media/image2.png".to_owned()),
                    png_ct.clone(),
                    image_bytes.clone(),
                ),
            ],
        )
        .await
        .expect("stage blobs");

    assert_eq!(
        server.upload_calls(),
        1,
        "identical content uploaded only once"
    );
    let desc = staged
        .put_asset(&image_bytes, &png_ct)
        .expect("staged descriptor");
    assert_eq!(desc.sha256, Sha256Hex::digest(&image_bytes));

    let fetched_staged = orchestrator
        .prefetch_descriptors(std::slice::from_ref(&desc))
        .await
        .expect("prefetch verified");
    assert_eq!(
        fetched_staged
            .get_asset(&desc.blob_ref, &desc.sha256)
            .expect("get"),
        image_bytes
    );

    // Tamper with stored bytes of identical length -> HashMismatch.
    let mut tampered = image_bytes.clone();
    tampered[0] ^= 0xAA;
    server.tamper(desc.blob_ref.id(), tampered);
    let err = orchestrator
        .prefetch_descriptors(&[desc])
        .await
        .expect_err("tampered SFS payload must fail SHA-256 verification");
    assert!(matches!(err, OfficeAssetError::HashMismatch { .. }));
}
