use std::sync::atomic::Ordering;

use super::*;
use crate::domain::fakes::FakeReleaseCatalog;
use crate::domain::ports::RuntimeReleaseCatalog;

const SHA: &str = "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6";
const DRV: &str = "/nix/store/aaaaaaaa-macro-agent-runtime-0.0.0.drv";
const DIGEST: &str = "0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c";

fn version(text: &str) -> Version {
    parse_version(text).expect("version")
}

/// A record as the release workflow writes it.
fn record(version: &str, major: u64) -> String {
    serde_json::json!({
        "version": version,
        "sourceSha": SHA,
        "digest": DIGEST,
        "muppetApi": 5,
        "major": major,
        "drvPath": DRV,
        "packages": {"teammate": version, "muppet": "0.0.0", "sdk": "1.2.3", "observability": "0.1.0"},
    })
    .to_string()
}

fn catalog(versions: &[(&str, u64)]) -> FakeReleaseCatalog {
    let catalog = FakeReleaseCatalog::default();
    for (text, major) in versions {
        catalog.put(&release_key(&version(text)), record(text, *major));
    }
    catalog
}

#[test]
fn parses_the_record_the_workflow_writes() {
    let release = RuntimeRelease::parse(&version("0.3.0"), record("0.3.0", 0).as_bytes())
        .expect("valid record");
    assert_eq!(release.version(), &version("0.3.0"));
    assert_eq!(release.source_sha(), SHA);
    assert_eq!(release.digest(), DIGEST);
    assert_eq!(release.muppet_api(), 5);
    assert_eq!(release.major(), 0);
    assert_eq!(release.drv_path(), DRV);
    assert_eq!(
        release.bundle_key(),
        format!("agent-runtime-bundles/{SHA}/runtime.tar.zst")
    );
}

#[test]
fn refuses_records_that_are_not_the_release_at_their_key() {
    let expected = version("1.0.0");
    let valid: serde_json::Value = serde_json::from_str(&record("1.0.0", 1)).expect("json");
    for (field, value, error) in [
        ("version", serde_json::json!("1.0.1"), "names version 1.0.1"),
        ("version", serde_json::json!("1.0.0+build"), "SemVer"),
        ("major", serde_json::json!(0), "major 0"),
        (
            "sourceSha",
            serde_json::json!(SHA.to_uppercase()),
            "sourceSha",
        ),
        ("sourceSha", serde_json::json!("abc"), "sourceSha"),
        ("digest", serde_json::json!(&DIGEST[1..]), "digest"),
        ("muppetApi", serde_json::json!(-1), "release record"),
        ("digest", serde_json::Value::Null, "release record"),
        (
            "drvPath",
            serde_json::json!("/nix/store/x.drv/y"),
            "drvPath",
        ),
        ("drvPath", serde_json::json!("/tmp/x.drv"), "drvPath"),
        ("drvPath", serde_json::Value::Null, "release record"),
    ] {
        let mut invalid = valid.clone();
        invalid[field] = value;
        let refused = RuntimeRelease::parse(&expected, invalid.to_string().as_bytes())
            .expect_err(field)
            .to_string();
        assert!(refused.contains(error), "{field}: {refused}");
    }
    let huge = vec![b' '; MAX_RECORD_BYTES + 1];
    assert!(matches!(
        RuntimeRelease::parse(&expected, &huge),
        Err(RuntimeReleaseError::TooLarge(_))
    ));
}

#[test]
fn versions_come_from_release_keys_only() {
    let versions = released_versions([
        "agent-runtime-bundles/releases/0.9.0.json",
        "agent-runtime-bundles/releases/0.10.0.json",
        "agent-runtime-bundles/releases/1.0.0-rc.1.json",
        "agent-runtime-bundles/releases/latest.json",
        "agent-runtime-bundles/releases/0.9.1.json.tmp",
        "agent-runtime-bundles/releases/v0.9.2.json",
        "agent-runtime-bundles/releases/0.9.3+build.json",
        "agent-runtime-bundles/releases/",
        "agent-runtime-bundles/0.9.4.json",
    ]);
    assert_eq!(
        versions,
        vec![version("0.9.0"), version("0.10.0"), version("1.0.0-rc.1")]
    );
}

#[tokio::test]
async fn newest_is_by_semver_not_by_text() {
    let catalog = catalog(&[("0.9.0", 0), ("0.10.0", 0), ("0.2.0", 0)]);
    assert_eq!(
        catalog.list_versions().await.expect("versions"),
        vec![version("0.2.0"), version("0.9.0"), version("0.10.0")]
    );
    let newest = catalog
        .newest_in_major(0)
        .await
        .expect("catalog")
        .expect("a release");
    assert_eq!(newest.version(), &version("0.10.0"));
}

#[tokio::test]
async fn newest_stays_in_its_major() {
    let catalog = catalog(&[("0.9.0", 0), ("1.0.0", 1), ("1.2.0", 1), ("2.0.0", 2)]);
    let newest = |major| {
        let catalog = &catalog;
        async move {
            catalog
                .newest_in_major(major)
                .await
                .expect("catalog")
                .map(|release| release.version().to_string())
        }
    };
    assert_eq!(newest(0).await.as_deref(), Some("0.9.0"));
    assert_eq!(newest(1).await.as_deref(), Some("1.2.0"));
    assert_eq!(newest(2).await.as_deref(), Some("2.0.0"));
    assert_eq!(newest(3).await, None);
}

#[tokio::test]
async fn a_release_outranks_its_prereleases() {
    let catalog = catalog(&[("1.0.0-rc.2", 1), ("1.0.0", 1), ("0.9.0", 0)]);
    let newest = catalog
        .newest_in_major(1)
        .await
        .expect("catalog")
        .expect("a release");
    assert_eq!(newest.version(), &version("1.0.0"));
}

#[tokio::test]
async fn newest_never_takes_a_prerelease() {
    let catalog = catalog(&[("0.9.0", 0), ("0.10.0-rc.1", 0), ("1.0.0-rc.1", 1)]);
    let newest = catalog
        .newest_in_major(0)
        .await
        .expect("catalog")
        .expect("a release");
    assert_eq!(newest.version(), &version("0.9.0"));
    assert!(catalog.newest_in_major(1).await.expect("catalog").is_none());
}

#[tokio::test]
async fn newest_skips_a_malformed_record() {
    let catalog = catalog(&[("0.9.0", 0)]);
    catalog.put(&release_key(&version("0.10.0")), "not json");
    catalog.put(&release_key(&version("0.11.0")), record("0.12.0", 0));
    let newest = catalog
        .newest_in_major(0)
        .await
        .expect("catalog")
        .expect("a release");
    assert_eq!(newest.version(), &version("0.9.0"));
    assert!(matches!(
        catalog.get(&version("0.10.0")).await,
        Err(RuntimeCatalogError::Malformed { .. })
    ));
}

#[tokio::test]
async fn an_empty_or_absent_catalog_has_no_release() {
    let catalog = catalog(&[]);
    assert!(catalog.newest_in_major(0).await.expect("catalog").is_none());
    assert!(
        catalog
            .get(&version("0.2.0"))
            .await
            .expect("catalog")
            .is_none()
    );
}

#[tokio::test]
async fn an_unreadable_catalog_fails() {
    let catalog = catalog(&[("0.9.0", 0)]);
    catalog.unavailable.store(true, Ordering::SeqCst);
    assert!(matches!(
        catalog.newest_in_major(0).await,
        Err(RuntimeCatalogError::Unavailable(_))
    ));
}
