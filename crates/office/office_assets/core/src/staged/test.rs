use loro::{LoroDoc, LoroMap};
use opc_core::{
    AssetDescriptor, AssetError, AssetStore, BlobRef, ContentType, PartPath, Sha256Hex,
};

use super::{OPC_ASSETS_CONTAINER, StagedAssetStore, collect_loro_asset_descriptors};
use crate::error::OfficeAssetError;
use crate::policy::AssetPolicy;

fn descriptor_for(id: &str, ct: &str, bytes: &[u8]) -> AssetDescriptor {
    AssetDescriptor {
        blob_ref: BlobRef::from_id(id).expect("valid id"),
        sha256: Sha256Hex::digest(bytes),
        content_type: ContentType::parse(ct).expect("valid ct"),
        byte_len: bytes.len() as u64,
    }
}

#[test]
fn staged_store_returns_verified_assets_and_deduplicates_put_asset() {
    let mut staged = StagedAssetStore::default();
    let png = b"\x89PNG\r\n\x1a\npayload".to_vec();
    let desc = descriptor_for("file-001", "image/png", &png);

    staged
        .insert_verified(desc.clone(), png.clone())
        .expect("insert");

    let put_result = staged
        .put_asset(&png, &desc.content_type)
        .expect("staged content lookup");
    assert_eq!(put_result, desc);

    let got = staged
        .get_asset(&desc.blob_ref, &desc.sha256)
        .expect("verified get");
    assert_eq!(got, png);
}

#[test]
fn staged_store_fails_closed_on_unstaged_put_and_hash_mismatch() {
    let mut staged = StagedAssetStore::default();
    let png = b"\x89PNG\r\n\x1a\npayload".to_vec();
    let ct = ContentType::parse("image/png").expect("valid");

    let err = staged
        .put_asset(&png, &ct)
        .expect_err("unstaged put must fail closed");
    assert!(matches!(err, AssetError::Storage(_)));

    let desc = descriptor_for("file-002", "image/png", &png);
    staged.insert_verified(desc.clone(), png).expect("insert");

    let wrong_sha = Sha256Hex::digest(b"different-bytes");
    let err = staged
        .get_asset(&desc.blob_ref, &wrong_sha)
        .expect_err("mismatched digest must fail closed");
    assert!(matches!(err, AssetError::HashMismatch { .. }));

    let missing = BlobRef::from_id("missing").expect("valid");
    let err = staged
        .get_asset(&missing, &desc.sha256)
        .expect_err("missing ref must fail");
    assert_eq!(err, AssetError::NotFound(missing));
}

#[test]
fn staged_store_enforces_size_and_batch_budgets() {
    let policy = AssetPolicy::new(8, 12, 2).expect("valid policy");
    let mut staged = StagedAssetStore::new(policy);

    let too_big = vec![1_u8; 9];
    let big_desc = descriptor_for("big", "image/png", &too_big);
    assert!(matches!(
        staged.insert_verified(big_desc, too_big.clone()),
        Err(OfficeAssetError::TooLarge {
            byte_len: 9,
            limit: 8
        })
    ));

    let ct = ContentType::parse("image/png").expect("valid");
    assert!(matches!(
        staged.put_asset(&too_big, &ct),
        Err(AssetError::TooLarge {
            byte_len: 9,
            limit: 8
        })
    ));

    let first = vec![2_u8; 7];
    let second = vec![3_u8; 7];
    staged
        .insert_verified(descriptor_for("a", "image/png", &first), first)
        .expect("fits");
    assert!(matches!(
        staged.insert_verified(descriptor_for("b", "image/png", &second), second),
        Err(OfficeAssetError::BatchBudgetExceeded {
            total_bytes: 14,
            limit: 12
        })
    ));
}

#[test]
fn collect_loro_asset_descriptors_returns_sorted_valid_entries() {
    let doc = LoroDoc::new();
    let map = doc.get_map(OPC_ASSETS_CONTAINER);
    let desc_b = descriptor_for("b-id", "image/jpeg", b"jpeg-data");
    let desc_a = descriptor_for("a-id", "image/png", b"png-data");

    map.insert(
        "/ppt/media/image2.jpg",
        serde_json::to_string(&desc_b).expect("json").as_str(),
    )
    .expect("insert");
    map.insert(
        "/ppt/media/image1.png",
        serde_json::to_string(&desc_a).expect("json").as_str(),
    )
    .expect("insert");
    doc.commit();

    let entries = collect_loro_asset_descriptors(&doc).expect("valid index");
    assert_eq!(
        entries,
        vec![
            (PartPath::parse("/ppt/media/image1.png").unwrap(), desc_a),
            (PartPath::parse("/ppt/media/image2.jpg").unwrap(), desc_b),
        ]
    );
}

#[test]
fn collect_loro_asset_descriptors_fails_closed_on_corrupt_entries() {
    let doc_bad_path = LoroDoc::new();
    let desc = descriptor_for("a-id", "image/png", b"png-data");
    doc_bad_path
        .get_map(OPC_ASSETS_CONTAINER)
        .insert(
            "/ppt/../evil.png",
            serde_json::to_string(&desc).expect("json").as_str(),
        )
        .expect("insert");
    assert!(matches!(
        collect_loro_asset_descriptors(&doc_bad_path),
        Err(OfficeAssetError::CorruptAssetIndex(_))
    ));

    let doc_bad_json = LoroDoc::new();
    doc_bad_json
        .get_map(OPC_ASSETS_CONTAINER)
        .insert("/ppt/media/image1.png", "{not-json")
        .expect("insert");
    assert!(matches!(
        collect_loro_asset_descriptors(&doc_bad_json),
        Err(OfficeAssetError::CorruptAssetIndex(_))
    ));

    let doc_inline_binary = LoroDoc::new();
    doc_inline_binary
        .get_map(OPC_ASSETS_CONTAINER)
        .insert("/ppt/media/image1.png", vec![1_u8, 2, 3])
        .expect("insert");
    assert!(matches!(
        collect_loro_asset_descriptors(&doc_inline_binary),
        Err(OfficeAssetError::CorruptAssetIndex(_))
    ));

    let doc_nested_map = LoroDoc::new();
    doc_nested_map
        .get_map(OPC_ASSETS_CONTAINER)
        .insert_container("/ppt/media/image1.png", LoroMap::new())
        .expect("insert");
    assert!(matches!(
        collect_loro_asset_descriptors(&doc_nested_map),
        Err(OfficeAssetError::CorruptAssetIndex(_))
    ));

    // Normalized-slash collision ("ppt/media/a.png" vs "/ppt/media/a.png") must fail closed.
    let doc_slash_collision = LoroDoc::new();
    let desc_json = serde_json::to_string(&desc).expect("json");
    let slash_map = doc_slash_collision.get_map(OPC_ASSETS_CONTAINER);
    slash_map
        .insert("ppt/media/a.png", desc_json.as_str())
        .expect("insert");
    slash_map
        .insert("/ppt/media/a.png", desc_json.as_str())
        .expect("insert");
    assert!(matches!(
        collect_loro_asset_descriptors(&doc_slash_collision),
        Err(OfficeAssetError::CorruptAssetIndex(_))
    ));

    // Case-insensitive OPC collision ("/ppt/media/a.png" vs "/ppt/media/A.PNG") must fail closed.
    let doc_case_collision = LoroDoc::new();
    let case_map = doc_case_collision.get_map(OPC_ASSETS_CONTAINER);
    case_map
        .insert("/ppt/media/a.png", desc_json.as_str())
        .expect("insert");
    case_map
        .insert("/ppt/media/A.PNG", desc_json.as_str())
        .expect("insert");
    assert!(matches!(
        collect_loro_asset_descriptors(&doc_case_collision),
        Err(OfficeAssetError::CorruptAssetIndex(_))
    ));
}
