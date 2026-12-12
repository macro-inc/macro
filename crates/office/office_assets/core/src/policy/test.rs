use opc_core::{ContentType, Sha256Hex};

use super::{
    AssetPolicy, AssetPolicyError, DEFAULT_MAX_ASSET_BYTES, DEFAULT_MAX_BATCH_BYTES,
    DEFAULT_MAX_CONCURRENCY, asset_upload_filename,
};

#[test]
fn default_policy_matches_documented_limits() {
    let policy = AssetPolicy::default();
    assert_eq!(policy.max_asset_bytes(), DEFAULT_MAX_ASSET_BYTES);
    assert_eq!(policy.max_batch_bytes(), DEFAULT_MAX_BATCH_BYTES);
    assert_eq!(policy.max_concurrency(), DEFAULT_MAX_CONCURRENCY);
}

#[test]
fn policy_rejects_zero_limits() {
    assert_eq!(
        AssetPolicy::new(0, 1024, 4),
        Err(AssetPolicyError::ZeroMaxAssetBytes)
    );
    assert_eq!(
        AssetPolicy::new(1024, 0, 4),
        Err(AssetPolicyError::ZeroMaxBatchBytes)
    );
    assert_eq!(
        AssetPolicy::new(1024, 2048, 0),
        Err(AssetPolicyError::ZeroMaxConcurrency)
    );

    let default = AssetPolicy::default();
    assert_eq!(
        default.with_max_asset_bytes(0),
        Err(AssetPolicyError::ZeroMaxAssetBytes)
    );
    assert_eq!(
        default.with_max_batch_bytes(0),
        Err(AssetPolicyError::ZeroMaxBatchBytes)
    );
    assert_eq!(
        default.with_max_concurrency(0),
        Err(AssetPolicyError::ZeroMaxConcurrency)
    );
}

#[test]
fn upload_filename_is_deterministic_and_strips_traversal_and_control_chars() {
    let sha = Sha256Hex::digest(b"png-payload");
    let png = ContentType::parse("image/png").expect("valid");
    let short_hash = &sha.as_str()[..16];

    let from_opc_path = asset_upload_filename(&sha, &png, Some("/ppt/media/Image1.PNG"));
    assert_eq!(
        from_opc_path,
        format!("office-asset-image1-{short_hash}.png")
    );

    let from_traversal =
        asset_upload_filename(&sha, &png, Some("../../etc/..\\..\\evil\0\r\nname (1).exe"));
    assert_eq!(
        from_traversal,
        format!("office-asset-evilname-1-{short_hash}.png")
    );
    assert!(!from_traversal.contains(".."));
    assert!(!from_traversal.contains('/'));
    assert!(!from_traversal.contains('\\'));
    assert!(
        from_traversal
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    );

    let without_hint = asset_upload_filename(&sha, &png, None);
    assert_eq!(without_hint, format!("office-asset-{short_hash}.png"));

    let only_dots = asset_upload_filename(&sha, &png, Some("../../.."));
    assert_eq!(only_dots, format!("office-asset-{short_hash}.png"));
}

#[test]
fn upload_filename_derives_extension_from_content_type_or_hint_fallback() {
    let sha = Sha256Hex::digest(b"payload");
    let short_hash = &sha.as_str()[..16];

    let svg = ContentType::parse("image/svg+xml; charset=utf-8").expect("valid");
    assert_eq!(
        asset_upload_filename(&sha, &svg, Some("/word/media/chart.bin")),
        format!("office-asset-chart-{short_hash}.svg")
    );

    let octet = ContentType::parse("application/octet-stream").expect("valid");
    assert_eq!(
        asset_upload_filename(&sha, &octet, Some("/word/embeddings/object1.emf")),
        format!("office-asset-object1-{short_hash}.emf")
    );
    assert_eq!(
        asset_upload_filename(&sha, &octet, Some("/word/embeddings/object1.bad!ext")),
        format!("office-asset-object1-{short_hash}.bin")
    );
    assert_eq!(
        asset_upload_filename(&sha, &octet, None),
        format!("office-asset-{short_hash}.bin")
    );

    // Unsafe or scriptable extensions from untrusted hints must fall back to "bin".
    for unsafe_hint in [
        "/word/embeddings/payload.html",
        "/word/embeddings/payload.js",
        "/word/embeddings/payload.svg",
        "/word/embeddings/payload.exe",
        "/word/embeddings/payload.sh",
    ] {
        assert_eq!(
            asset_upload_filename(&sha, &octet, Some(unsafe_hint)),
            format!("office-asset-payload-{short_hash}.bin"),
            "unsafe hint {unsafe_hint} must fall back to .bin"
        );
    }
}
