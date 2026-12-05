use super::*;
use crate::domain::fakes::{FakeImageCatalog, FixedClock, now};
use crate::domain::image_upgrade::{ImageFileName, Sha256};

fn version(version: &str) -> ImageVersion {
    ImageVersion::try_new(version).unwrap()
}

fn files(digit: char) -> Vec<ImageFile> {
    [
        ImageFileName::BootArgs,
        ImageFileName::RootfsExt4,
        ImageFileName::Vmlinux,
    ]
    .into_iter()
    .map(|name| ImageFile {
        name,
        sha256: Sha256::try_new(&digit.to_string().repeat(64)).unwrap(),
        bytes: 7,
    })
    .collect()
}

fn ci() -> Actor {
    Actor::try_new("https://github.com/macro-inc/macro/actions/runs/1").unwrap()
}

fn publish(image: &str, digit: char) -> ImagesCommand {
    ImagesCommand::Publish {
        version: version(image),
        source_sha: SourceSha::try_new(&"c".repeat(40)).unwrap(),
        files: files(digit),
        by: ci(),
    }
}

fn admin() -> ImageAdmin<FakeImageCatalog, FixedClock> {
    ImageAdmin::new(FakeImageCatalog::default(), FixedClock)
}

#[tokio::test]
async fn publishing_is_idempotent_and_a_version_never_changes_its_files() {
    let admin = admin();

    let ImagesOutcome::Published { release } = admin
        .run(publish("macro-box-agent/2026-12-04a", 'a'))
        .await
        .unwrap()
    else {
        panic!("not published");
    };
    assert_eq!(release.version, version("macro-box-agent/2026-12-04a"));
    assert_eq!(release.published_at, now());
    assert_eq!(
        admin
            .run(publish("macro-box-agent/2026-12-04a", 'a'))
            .await
            .unwrap(),
        ImagesOutcome::Published { release }
    );

    assert!(matches!(
        admin.run(publish("macro-box-agent/2026-12-04a", 'b')).await,
        Err(ImageAdminError::VersionReused(reused)) if reused == version("macro-box-agent/2026-12-04a")
    ));
}

#[tokio::test]
async fn a_version_an_upgrade_rolled_out_publishes_only_with_its_files() {
    let admin = admin();
    admin.catalog.rolled_out.lock().unwrap().insert(
        version("macro-box/2026-12-01a"),
        ImageFiles::try_new(files('a')).unwrap(),
    );

    assert!(matches!(
        admin.run(publish("macro-box/2026-12-01a", 'b')).await,
        Err(ImageAdminError::VersionReused(_))
    ));
    assert!(
        admin
            .run(publish("macro-box/2026-12-01a", 'a'))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn publishing_refuses_files_that_are_not_the_three() {
    let mut missing = files('a');
    missing.pop();

    let ran = admin()
        .run(ImagesCommand::Publish {
            version: version("macro-box/2026-12-04a"),
            source_sha: SourceSha::try_new(&"c".repeat(40)).unwrap(),
            files: missing,
            by: ci(),
        })
        .await;

    assert!(matches!(ran, Err(ImageAdminError::Files(_))));
}

#[tokio::test]
async fn set_desired_needs_a_published_version_and_what_was_read() {
    let admin = admin();
    let set = |image: &str, expected: Option<&str>| ImagesCommand::SetDesired {
        family: ImageFamily::Agent,
        version: version(image),
        expected: expected.map(version),
        by: ci(),
    };

    assert!(matches!(
        admin.run(set("macro-box-agent/2026-12-04a", None)).await,
        Err(ImageAdminError::NotPublished(_))
    ));

    admin
        .run(publish("macro-box-agent/2026-12-04a", 'a'))
        .await
        .unwrap();
    admin
        .run(publish("macro-box-agent/2026-12-05a", 'b'))
        .await
        .unwrap();
    // Published is not enough: new computers would boot an image no host holds.
    assert!(matches!(
        admin.run(set("macro-box-agent/2026-12-04a", None)).await,
        Err(ImageAdminError::NotStaged(_))
    ));
    admin.catalog.stage(&version("macro-box-agent/2026-12-04a"));
    admin.catalog.stage(&version("macro-box-agent/2026-12-05a"));
    assert_eq!(
        admin
            .run(set("macro-box-agent/2026-12-04a", None))
            .await
            .unwrap(),
        ImagesOutcome::Desired {
            desired: DesiredImage {
                family: ImageFamily::Agent,
                version: version("macro-box-agent/2026-12-04a"),
                set_by: ci(),
                set_at: now(),
            }
        }
    );

    // Decided from a stale read: nothing changes.
    assert!(matches!(
        admin.run(set("macro-box-agent/2026-12-05a", None)).await,
        Err(ImageAdminError::Changed { family: ImageFamily::Agent, current: Some(current) })
            if current == version("macro-box-agent/2026-12-04a")
    ));
    assert!(
        admin
            .run(set(
                "macro-box-agent/2026-12-05a",
                Some("macro-box-agent/2026-12-04a")
            ))
            .await
            .is_ok()
    );
    // Families are independent: the regular family is still unset.
    assert_eq!(admin.catalog.desired.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn status_counts_each_family_with_a_desired_image() {
    let admin = admin();
    admin
        .run(publish("macro-box-agent/2026-12-04a", 'a'))
        .await
        .unwrap();
    admin.catalog.stage(&version("macro-box-agent/2026-12-04a"));
    admin
        .run(ImagesCommand::SetDesired {
            family: ImageFamily::Agent,
            version: version("macro-box-agent/2026-12-04a"),
            expected: None,
            by: ci(),
        })
        .await
        .unwrap();
    admin.catalog.convergence.lock().unwrap().insert(
        ImageFamily::Agent,
        Convergence {
            converged: 3,
            drifted: 2,
            due: vec![ComputerId::new_from_uuid(Uuid::from_u128(1))],
        },
    );

    let ImagesOutcome::Status { families, upgrade } =
        admin.run(ImagesCommand::Status {}).await.unwrap()
    else {
        panic!("not status");
    };

    assert_eq!(families.len(), 1);
    assert_eq!(families[0].desired.family, ImageFamily::Agent);
    assert_eq!((families[0].converged, families[0].drifted), (3, 2));
    assert_eq!(upgrade, None);
    // Counting asks for no due computers.
    assert_eq!(admin.catalog.asked.lock().unwrap()[0].2, 0);
}

#[test]
fn image_files_live_beside_the_version_named_by_their_digest() {
    let file = &files('a')[0];
    assert_eq!(
        image_file_key(&version("macro-box/2026-12-04a"), file),
        format!(
            "firecracker-images/macro-box/2026-12-04a/{}-boot_args.zst",
            "a".repeat(64)
        )
    );
}

#[test]
fn a_command_and_outcome_are_camel_case_json() {
    let command: ImagesCommand = serde_json::from_value(serde_json::json!({
        "command": "setDesired",
        "family": "regular",
        "version": "macro-box/2026-12-04a",
        "expected": null,
        "by": "operator",
    }))
    .unwrap();
    assert_eq!(command.kind(), ImagesCommandKind::SetDesired);
    assert_eq!(command.target().as_deref(), Some("macro-box/2026-12-04a"));

    for refused in [
        serde_json::json!({ "command": "publish", "version": "macro-box/2026-12-04a",
            "sourceSha": "C".repeat(40), "files": [], "by": "ci" }),
        serde_json::json!({ "command": "setDesired", "family": "agent",
            "version": "macro-box/2026-12-04a", "expected": null, "by": " " }),
        serde_json::json!({ "command": "status", "family": "agent" }),
    ] {
        assert!(
            serde_json::from_value::<ImagesCommand>(refused.clone()).is_err(),
            "{refused}"
        );
    }
}

#[tokio::test]
async fn new_computers_boot_their_familys_desired_image_and_none_without_one() {
    let catalog = FakeImageCatalog::default();
    catalog.releases.lock().unwrap().push(ImageRelease {
        version: version("macro-box-agent/2026-12-04a"),
        source_sha: SourceSha::try_new(&"c".repeat(40)).unwrap(),
        files: ImageFiles::try_new(files('a')).unwrap(),
        published_by: ci(),
        published_at: now(),
        staged: true,
    });
    catalog
        .set_desired(
            ImageFamily::Agent,
            None,
            &version("macro-box-agent/2026-12-04a"),
            &ci(),
            now(),
        )
        .await
        .unwrap()
        .unwrap();
    let images = DesiredImages(catalog);

    assert_eq!(
        images
            .image_for(ComputerRole::Agent)
            .await
            .unwrap()
            .as_str(),
        "macro-box-agent/2026-12-04a"
    );
    assert!(matches!(
        images.image_for(ComputerRole::Person).await,
        Err(NewImageError::NotSet(ImageFamily::Regular))
    ));
    assert_eq!(images.every().await.unwrap().len(), 1);
}
