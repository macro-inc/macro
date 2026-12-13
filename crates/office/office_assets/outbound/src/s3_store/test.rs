use office_assets_core::{AssetDocumentScope, AsyncAssetBlobStore, OfficeAssetError};
use opc_core::{BlobRef, ContentType, Sha256Hex};

use super::{office_asset_key, office_asset_prefix};
use crate::test_support::{FakeS3Entry, FakeS3Server, test_scope};

#[tokio::test]
async fn put_and_get_store_under_private_document_scoped_key_and_preserve_content_type() {
    let server = FakeS3Server::start().await;
    let store = server.store();
    let doc_a = test_scope();
    let doc_b =
        AssetDocumentScope::parse("01900000-0000-7000-8000-000000000002").expect("valid scope");
    let png_ct = ContentType::parse("image/png").expect("valid");
    let payload = b"\x89PNG\r\n\x1a\nprivate-office-asset".to_vec();
    let sha = Sha256Hex::digest(&payload);

    let blob_ref = store
        .put_blob(&doc_a, &sha, &png_ct, payload.clone())
        .await
        .expect("put blob");
    assert_eq!(blob_ref, BlobRef::from_document_sha256(&sha));
    assert_eq!(
        server.keys(),
        vec![office_asset_key(doc_a.as_str(), sha.as_str())]
    );
    assert_eq!(
        office_asset_prefix(doc_a.as_str()),
        format!("office-assets/{}/", doc_a.as_str())
    );

    // Repeating put for the same document & bytes is idempotent (same key, no orphan blobs).
    let blob_ref_2 = store
        .put_blob(&doc_a, &sha, &png_ct, payload.clone())
        .await
        .expect("idempotent put");
    assert_eq!(blob_ref_2, blob_ref);
    assert_eq!(server.keys().len(), 1);

    // Same document fetches bytes + stored content type.
    let fetched = store
        .get_blob(&doc_a, &blob_ref, payload.len())
        .await
        .expect("get blob");
    assert_eq!(fetched.bytes, payload);
    assert_eq!(fetched.content_type, png_ct);

    // Cross-document read is mathematically isolated -> NotFound (zero IDOR).
    let err = store
        .get_blob(&doc_b, &blob_ref, payload.len())
        .await
        .expect_err("other doc must not read doc A blob");
    assert!(matches!(err, OfficeAssetError::NotFound(_)));
}

#[tokio::test]
async fn get_blob_enforces_streaming_size_limit_scheme_and_sha256_integrity() {
    let server = FakeS3Server::start().await;
    let store = server.store();
    let scope = test_scope();

    // Non-`doc:` scheme is rejected.
    let sfs_ref = BlobRef::from_id(Sha256Hex::digest(b"abc").as_str()).expect("valid");
    assert!(matches!(
        store.get_blob(&scope, &sfs_ref, 1024).await,
        Err(OfficeAssetError::InvalidBlobRef(_))
    ));

    // Chunked response without Content-Length still enforces max_bytes while streaming.
    let payload = b"0123456789abcdefghij".to_vec(); // 20 bytes
    let sha = Sha256Hex::digest(&payload);
    let key = office_asset_key(scope.as_str(), sha.as_str());
    server.insert_raw(
        &key,
        FakeS3Entry {
            bytes: payload.clone(),
            content_type: "image/webp".to_owned(),
            chunked_without_length: true,
            fake_content_length: None,
        },
    );

    let blob_ref = BlobRef::from_document_sha256(&sha);
    assert!(matches!(
        store.get_blob(&scope, &blob_ref, 10).await,
        Err(OfficeAssetError::TooLarge { limit: 10, .. })
    ));

    let ok = store
        .get_blob(&scope, &blob_ref, 20)
        .await
        .expect("exact bound succeeds");
    assert_eq!(ok.bytes, payload);
    assert_eq!(ok.content_type.as_str(), "image/webp");

    // Corrupted S3 object fails closed with HashMismatch.
    server.tamper(
        scope.as_str(),
        sha.as_str(),
        b"tampered-same-len-xx".to_vec(),
    );
    assert!(matches!(
        store.get_blob(&scope, &blob_ref, 20).await,
        Err(OfficeAssetError::HashMismatch { .. })
    ));
}

#[tokio::test]
async fn copy_and_delete_document_assets_paginate_and_isolate_documents() {
    let server = FakeS3Server::start().await;
    server.set_list_page_size(2);
    let store = server.store();
    let src = test_scope();
    let dst =
        AssetDocumentScope::parse("01900000-0000-7000-8000-000000000099").expect("valid scope");
    let png_ct = ContentType::parse("image/png").expect("valid");

    let mut shas = Vec::new();
    for i in 0..3_u8 {
        let bytes = vec![i + 1; 16];
        let sha = Sha256Hex::digest(&bytes);
        store
            .put_blob(&src, &sha, &png_ct, bytes)
            .await
            .expect("put");
        shas.push(sha);
    }

    // Copy across multiple list pages (page size = 2, 3 objects).
    let copied = store
        .copy_document_assets(src.as_str(), dst.as_str())
        .await
        .expect("copy assets");
    assert_eq!(copied, 3);
    assert_eq!(server.copy_calls(), 3);

    // Destination document can read every copied blob with original content type.
    for (i, sha) in shas.iter().enumerate() {
        let fetched = store
            .get_blob(&dst, &BlobRef::from_document_sha256(sha), 64)
            .await
            .expect("read copied blob");
        assert_eq!(fetched.bytes, vec![(i as u8) + 1; 16]);
        assert_eq!(fetched.content_type, png_ct);
    }

    // Deleting source removes only source prefix; destination stays intact.
    let deleted = store
        .delete_document_assets(src.as_str())
        .await
        .expect("delete src assets");
    assert_eq!(deleted, 3);
    assert_eq!(server.delete_calls(), 2);

    assert!(matches!(
        store
            .get_blob(&src, &BlobRef::from_document_sha256(&shas[0]), 64)
            .await,
        Err(OfficeAssetError::NotFound(_))
    ));
    assert!(
        store
            .get_blob(&dst, &BlobRef::from_document_sha256(&shas[0]), 64)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn delete_document_assets_returns_error_on_s3_partial_delete_failures() {
    let server = FakeS3Server::start().await;
    let store = server.store();
    let scope = test_scope();
    let png_ct = ContentType::parse("image/png").expect("valid");

    let bytes = b"cannot-delete-me".to_vec();
    let sha = Sha256Hex::digest(&bytes);
    store
        .put_blob(&scope, &sha, &png_ct, bytes)
        .await
        .expect("put");
    server.fail_delete_key(&office_asset_key(scope.as_str(), sha.as_str()));

    let err = store
        .delete_document_assets(scope.as_str())
        .await
        .expect_err("partial delete error in HTTP 200 DeleteResult must fail");
    assert!(
        matches!(err, OfficeAssetError::Backend(ref msg) if msg.contains("AccessDenied")),
        "unexpected error: {err:?}"
    );
}
