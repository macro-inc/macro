use clap::Parser;

use super::*;

/// `images` alone, as the root parses it.
#[derive(Debug, clap::Parser)]
struct Root {
    #[command(subcommand)]
    images: ImagesCommandLine,
}

fn parse(line: &[&str]) -> Result<ImagesCommandLine, clap::Error> {
    Root::try_parse_from(std::iter::once("images").chain(line.iter().copied()))
        .map(|root| root.images)
}

#[test]
fn set_desired_takes_a_family_a_version_and_what_was_read() {
    let ImagesCommandLine::SetDesired {
        family,
        version,
        expected,
        by,
        yes,
    } = parse(&[
        "set-desired",
        "agent",
        "macro-box-agent/2026-12-04a",
        "--expected",
        "macro-box-agent/2026-12-03e",
        "--by",
        "ci",
    ])
    .unwrap()
    else {
        panic!("not set-desired");
    };
    assert_eq!(family, ImageFamily::Agent);
    assert_eq!(version.as_str(), "macro-box-agent/2026-12-04a");
    assert_eq!(
        expected,
        Some(Expected(Some(
            ImageVersion::try_new("macro-box-agent/2026-12-03e").unwrap()
        )))
    );
    assert_eq!(by.as_str(), "ci");
    assert!(!yes);

    let ImagesCommandLine::SetDesired { expected, .. } = parse(&[
        "set-desired",
        "regular",
        "macro-box/2026-12-04a",
        "--expected",
        "unset",
        "--by",
        "ci",
    ])
    .unwrap() else {
        panic!("not set-desired");
    };
    assert_eq!(expected, Some(Expected(None)));
}

#[test]
fn set_desired_refuses_a_mutable_version_or_unknown_family() {
    for line in [
        &[
            "set-desired",
            "agent",
            "macro-box-agent/latest",
            "--by",
            "ci",
        ][..],
        &["set-desired", "gpu", "macro-box/2026-12-04a", "--by", "ci"][..],
        &[
            "set-desired",
            "agent",
            "macro-box-agent/2026-12-04a",
            "--by",
            "",
        ][..],
    ] {
        assert!(parse(line).is_err(), "{line:?}");
    }
}

#[test]
fn publish_reads_the_workflows_manifest() {
    let directory = std::env::temp_dir().join(format!("images-test-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let manifest = directory.join("files.json");
    let files: Vec<serde_json::Value> = ["boot_args", "rootfs.ext4", "vmlinux"]
        .iter()
        .map(|name| serde_json::json!({ "name": name, "sha256": "a".repeat(64), "bytes": 7 }))
        .collect();
    std::fs::write(
        &manifest,
        serde_json::json!({ "source_sha": "b".repeat(40), "files": files }).to_string(),
    )
    .unwrap();

    let ImagesCommandLine::Publish {
        version,
        manifest: path,
        by,
        yes,
    } = parse(&[
        "publish",
        "--version",
        "macro-box-agent/2026-12-04a",
        "--manifest",
        manifest.to_str().unwrap(),
        "--by",
        "ci",
    ])
    .unwrap()
    else {
        panic!("not publish");
    };
    assert!(!yes);
    let ImagesCommand::Publish {
        version,
        source_sha,
        files,
        ..
    } = publish(version, &path, by).unwrap()
    else {
        panic!("not publish");
    };
    assert_eq!(version.as_str(), "macro-box-agent/2026-12-04a");
    assert_eq!(source_sha.as_str(), "b".repeat(40));
    assert_eq!(files.len(), 3);

    std::fs::write(&manifest, r#"{"source_sha": "main", "files": []}"#).unwrap();
    assert!(
        publish(
            ImageVersion::try_new("macro-box/2026-12-04a").unwrap(),
            &manifest,
            Actor::try_new("ci").unwrap()
        )
        .is_err()
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn wait_staged_takes_a_version_and_a_timeout() {
    let ImagesCommandLine::WaitStaged {
        version,
        timeout_minutes,
    } = parse(&["wait-staged", "macro-box-agent/2026-12-04a"]).unwrap()
    else {
        panic!("not wait-staged");
    };
    assert_eq!(version.as_str(), "macro-box-agent/2026-12-04a");
    assert_eq!(timeout_minutes, 180);
    assert!(parse(&["wait-staged", "macro-box-agent/latest"]).is_err());
}

#[test]
fn a_release_is_staged_pending_or_not_published() {
    let release = |version: &str, staged: bool| ImageRelease {
        version: ImageVersion::try_new(version).unwrap(),
        source_sha: SourceSha::try_new(&"b".repeat(40)).unwrap(),
        files: hosted_runtimes_core::image_upgrade::ImageFiles::try_new(
            ["vmlinux", "rootfs.ext4", "boot_args"]
                .iter()
                .map(|name| {
                    serde_json::from_value(
                        serde_json::json!({ "name": name, "sha256": "a".repeat(64), "bytes": 7 }),
                    )
                    .unwrap()
                })
                .collect(),
        )
        .unwrap(),
        published_by: Actor::try_new("ci").unwrap(),
        published_at: chrono::Utc::now(),
        staged,
    };
    let releases = [
        release("macro-box/2026-12-05a", false),
        release("macro-box/2026-12-04a", true),
    ];
    let version = |version: &str| ImageVersion::try_new(version).unwrap();

    assert_eq!(
        staging(&releases, &version("macro-box/2026-12-04a")),
        Staging::Staged
    );
    assert_eq!(
        staging(&releases, &version("macro-box/2026-12-05a")),
        Staging::Pending
    );
    assert_eq!(
        staging(&releases, &version("macro-box/2026-12-06a")),
        Staging::NotPublished
    );
}
