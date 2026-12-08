use super::*;

#[test]
fn the_bucket_comes_from_nix_cache_url() {
    assert_eq!(
        bucket_of("s3://macro-nix-cache?region=us-east-1").unwrap(),
        ("macro-nix-cache".to_owned(), "us-east-1".to_owned())
    );
    assert_eq!(
        bucket_of("s3://macro-nix-cache?compression=zstd&region=us-west-2").unwrap(),
        ("macro-nix-cache".to_owned(), "us-west-2".to_owned())
    );
    for url in [
        "https://macro-nix-cache?region=us-east-1",
        "s3://macro-nix-cache",
        "s3://macro-nix-cache?compression=zstd",
        "s3://Macro?region=us-east-1",
        "s3://macro-nix-cache?region=",
    ] {
        assert!(bucket_of(url).is_err(), "{url}");
    }
}

#[test]
fn the_package_version_owns_the_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("package.json");
    std::fs::write(
        &path,
        r#"{"name": "@macro-inc/teammate", "version": "4.1.0"}"#,
    )
    .unwrap();
    assert_eq!(
        package_version(&path).unwrap().version(),
        &semver::Version::new(4, 1, 0)
    );
    std::fs::write(&path, r#"{"version": "4.1.0-rc.1"}"#).unwrap();
    assert!(package_version(&path).is_err());
}

#[test]
fn a_built_bundle_is_read_from_its_directory() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = serde_json::json!({
        "version": "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6",
        "digest": "0".repeat(64),
        "muppetApi": 11,
        "teammateVersion": "4.1.0",
        "teammateMuppetApi": 11,
        "muppetVersion": "11.0.0",
        "sdkVersion": "0.7.0",
        "observabilityVersion": "0.3.0",
    });
    std::fs::write(dir.path().join("manifest.json"), manifest.to_string()).unwrap();
    let bundle = built_bundle(dir.path()).unwrap();
    assert_eq!(bundle.manifest.teammate_version, "4.1.0");
    assert_eq!(bundle.archive, dir.path().join("runtime.tar.zst"));
    assert_eq!(bundle.manifest_bytes, manifest.to_string().into_bytes());
}
