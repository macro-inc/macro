use super::*;

#[test]
fn fake_asset_store_deduplicates_counts_and_injects_faults() {
    let mut store = FakeAssetStore::new();
    let png = ContentType::parse("image/png").expect("valid");
    let data = b"\x89PNG\r\n\x1a\nfake-bytes";

    let d1 = store.put_asset(data, &png).expect("put 1");
    let d2 = store.put_asset(data, &png).expect("put 2");
    assert_eq!(d1, d2);
    assert_eq!(store.len(), 1);
    assert_eq!(store.put_count(), 2);
    assert_eq!(store.get_count(), 0);
    assert!(store.contains(&d1.blob_ref));
    assert_eq!(store.content_type_of(&d1.blob_ref), Some(&png));

    let fetched = store.get_asset(&d1.blob_ref, &d1.sha256).expect("get");
    assert_eq!(fetched, data);
    assert_eq!(store.get_count(), 1);

    // Fault injection: corrupt bytes -> HashMismatch.
    assert!(store.corrupt_blob(&d1.blob_ref, b"tampered".to_vec()));
    assert!(matches!(
        store.get_asset(&d1.blob_ref, &d1.sha256),
        Err(AssetError::HashMismatch { .. })
    ));

    // Fault injection: delete blob -> NotFound.
    assert!(store.delete_blob(&d1.blob_ref));
    assert!(matches!(
        store.get_asset(&d1.blob_ref, &d1.sha256),
        Err(AssetError::NotFound(_))
    ));

    // Size limit enforcement.
    store.set_max_blob_size(Some(4));
    assert!(matches!(
        store.put_asset(b"12345", &png),
        Err(AssetError::TooLarge {
            byte_len: 5,
            limit: 4
        })
    ));
}
