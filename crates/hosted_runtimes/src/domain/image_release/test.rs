use semver::Version;

use super::*;

const RECORD: &str = r#"{
    "version": "1.4.2",
    "sourceSha": "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6",
    "drvPath": "/nix/store/aaaaaaaa-macro-box-firecracker.drv",
    "runtimeVersion": "2.3.0",
    "files": [
        {"name": "rootfs.ext4", "sha256": "1111111111111111111111111111111111111111111111111111111111111111", "bytes": 3},
        {"name": "vmlinux", "sha256": "2222222222222222222222222222222222222222222222222222222222222222", "bytes": 2},
        {"name": "boot_args", "sha256": "3333333333333333333333333333333333333333333333333333333333333333", "bytes": 1}
    ],
    "addedLater": true
}"#;

#[test]
fn a_release_record_names_its_image_files_and_baked_runtime() {
    let version = Version::new(1, 4, 2);
    let release = ImageRelease::parse(&version, RECORD.as_bytes()).unwrap();
    assert_eq!(release.version(), &version);
    assert_eq!(release.image().as_str(), "macro-box/1.4.2");
    assert_eq!(release.runtime_version(), &Version::new(2, 3, 0));
    assert_eq!(
        release.source_sha(),
        "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6"
    );
    let rootfs = &release.files().files()[1];
    assert_eq!(
        release.file_key(rootfs),
        "firecracker-images/macro-box/1.4.2/1111111111111111111111111111111111111111111111111111111111111111-rootfs.ext4.zst"
    );
    assert_eq!(
        image_release_key(&version),
        "firecracker-images/releases/1.4.2.json"
    );
}

#[test]
fn a_record_that_is_not_its_keys_release_is_refused() {
    let other = Version::new(1, 4, 3);
    assert!(matches!(
        ImageRelease::parse(&other, RECORD.as_bytes()),
        Err(ImageReleaseError::WrongVersion { .. })
    ));
    let version = Version::new(1, 4, 2);
    for (from, to, expected) in [
        ("4f5c7d69", "4F5C7D69", "sourceSha"),
        (
            "/nix/store/aaaaaaaa-macro-box-firecracker.drv",
            "macro-box.drv",
            "drvPath",
        ),
        (
            "\"runtimeVersion\": \"2.3.0\"",
            "\"runtimeVersion\": \"2.3\"",
            "runtimeVersion",
        ),
        (r#"{"name": "boot_args""#, r#"{"name": "vmlinux""#, "files"),
    ] {
        let record = RECORD.replace(from, to);
        assert!(
            ImageRelease::parse(&version, record.as_bytes()).is_err(),
            "{expected}"
        );
    }
}

#[test]
fn only_release_keys_name_versions() {
    let versions = released_image_versions([
        "firecracker-images/releases/1.10.0.json",
        "firecracker-images/releases/1.9.3.json",
        "firecracker-images/releases/notes.txt",
        "firecracker-images/macro-box/1.9.3/x-vmlinux.zst",
        "firecracker-images/releases/1.9.3.json",
    ]);
    assert_eq!(
        versions,
        vec![Version::new(1, 9, 3), Version::new(1, 10, 0)]
    );
}
