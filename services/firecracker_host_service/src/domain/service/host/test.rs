use chrono::{TimeZone, Utc};
use firecracker_host_api::{
    GoldenImage, GoldenKey, GoldenState, GoldenUsage, GuestImage, ImageFileName, ImageFileSource,
    ImageState, Sha256Digest, SourceUrl, StageImage, StoragePoolUsage,
};

use super::super::test::{FakeMachines, FakeStore, Host, computer_id, create_request, host_with};
use crate::domain::metrics::StorageUsage;
use crate::domain::ports::GoldenDeletion;
use crate::domain::service::{GoldenInUse, HostError};

const NEXT: &str = "macro-box/2026-11-24a";

fn image(name: &str) -> GuestImage {
    GuestImage::try_new(name).unwrap()
}

async fn running_host() -> Host {
    let host = host_with(FakeStore::default(), FakeMachines::default(), 2).await;
    host.service
        .create(computer_id(), create_request(1, true))
        .await
        .unwrap();
    host
}

fn file(name: ImageFileName, url: &str) -> ImageFileSource {
    ImageFileSource {
        name,
        url: SourceUrl(url.to_owned()),
        sha256: Sha256Digest::try_new("a".repeat(64)).unwrap(),
        bytes: 1,
    }
}

fn request(files: Vec<ImageFileSource>) -> StageImage {
    StageImage {
        image: image(NEXT),
        files,
    }
}

#[tokio::test]
async fn an_image_with_its_three_files_over_https_is_staged() {
    let host = running_host().await;
    let staged = host
        .service
        .stage_image(request(vec![
            file(ImageFileName::Vmlinux, "https://bucket/vmlinux.zst"),
            file(ImageFileName::RootfsExt4, "https://bucket/rootfs.ext4.zst"),
            file(ImageFileName::BootArgs, "https://bucket/boot_args.zst"),
        ]))
        .unwrap();
    assert_eq!(staged.state, ImageState::Staging);
}

#[tokio::test]
async fn a_missing_or_repeated_file_or_plain_http_is_refused() {
    let host = running_host().await;
    for files in [
        vec![
            file(ImageFileName::Vmlinux, "https://bucket/a"),
            file(ImageFileName::RootfsExt4, "https://bucket/b"),
        ],
        vec![
            file(ImageFileName::Vmlinux, "https://bucket/a"),
            file(ImageFileName::Vmlinux, "https://bucket/a"),
            file(ImageFileName::BootArgs, "https://bucket/c"),
        ],
        vec![
            file(ImageFileName::Vmlinux, "http://bucket/a"),
            file(ImageFileName::RootfsExt4, "https://bucket/b"),
            file(ImageFileName::BootArgs, "https://bucket/c"),
        ],
    ] {
        let refused = host.service.stage_image(request(files)).unwrap_err();
        assert!(
            matches!(refused, HostError::InvalidRequest(_)),
            "{refused:?}"
        );
    }
}

#[tokio::test]
async fn the_host_reports_its_last_storage_reading_with_its_age() {
    let host = host_with(FakeStore::default(), FakeMachines::default(), 2).await;
    assert_eq!(host.service.host().storage_pool, None);

    let measured = std::time::Instant::now();
    host.service.record_storage_pool(
        StorageUsage {
            used_bytes: 850,
            available_bytes: 150,
        },
        measured,
    );

    assert_eq!(
        host.service
            .storage_pool(measured + std::time::Duration::from_secs(12)),
        Some(StoragePoolUsage {
            used_bytes: 850,
            total_bytes: 1000,
            age_millis: 12_000,
        })
    );
}

fn ready_golden(image_name: &str) -> GoldenImage {
    GoldenImage {
        key: GoldenKey {
            image: image(image_name),
            vcpus: 2,
            memory_mib: 2048,
        },
        state: GoldenState::Ready {
            created_at: Utc.timestamp_opt(1_800_000_000, 0).unwrap(),
        },
    }
}

#[tokio::test]
async fn a_goldens_usage_counts_its_computers_and_its_clones() {
    let host = running_host().await;
    let running = ready_golden("macro-box/2026-11-17");
    let old = ready_golden("macro-box/2026-11-01");
    *host.goldens.2.lock().unwrap() = vec![running.clone(), old.clone()];
    host.disks.2.lock().unwrap().insert(old.key.clone(), 2);

    assert_eq!(
        host.service.golden_usage().await.unwrap(),
        vec![
            GoldenUsage {
                key: running.key,
                state: running.state,
                clones: 0,
                computers: 1,
            },
            GoldenUsage {
                key: old.key,
                state: old.state,
                clones: 2,
                computers: 0,
            },
        ]
    );
}

/// The host decides on its own: a control plane asking to delete a golden
/// that a computer here runs is refused, whatever it believed.
#[tokio::test]
async fn a_golden_a_computer_runs_is_refused_and_kept() {
    let host = running_host().await;
    let running = ready_golden("macro-box/2026-11-17");
    *host.goldens.2.lock().unwrap() = vec![running.clone()];

    let refused = host
        .service
        .delete_golden(running.key.clone())
        .await
        .unwrap_err();

    assert!(
        matches!(
            refused,
            HostError::GoldenInUse(_, GoldenInUse::Computers(1))
        ),
        "{refused:?}"
    );
    assert_eq!(refused.code(), firecracker_host_api::ErrorCode::GoldenInUse);
    assert_eq!(*host.goldens.2.lock().unwrap(), vec![running]);
}

#[tokio::test]
async fn a_golden_storage_keeps_is_refused_and_an_unused_one_is_deleted() {
    let host = running_host().await;
    let old = ready_golden("macro-box/2026-11-01");
    *host.goldens.2.lock().unwrap() = vec![old.clone()];

    for (kept, reason) in [
        (GoldenDeletion::Cloned, GoldenInUse::Cloned),
        (GoldenDeletion::BuildUnderWay, GoldenInUse::BuildUnderWay),
    ] {
        *host.goldens.3.lock().unwrap() = kept;
        let refused = host
            .service
            .delete_golden(old.key.clone())
            .await
            .unwrap_err();
        assert!(
            matches!(refused, HostError::GoldenInUse(_, found) if found == reason),
            "{refused:?}"
        );
        assert_eq!(*host.goldens.2.lock().unwrap(), vec![old.clone()]);
    }

    *host.goldens.3.lock().unwrap() = GoldenDeletion::Deleted;
    host.service.delete_golden(old.key.clone()).await.unwrap();
    assert!(host.goldens.2.lock().unwrap().is_empty());
}

#[tokio::test]
async fn deleting_a_golden_whose_image_name_escapes_its_directory_is_refused() {
    let host = running_host().await;
    let refused = host
        .service
        .delete_golden(GoldenKey {
            image: image("macro-box/../.."),
            vcpus: 2,
            memory_mib: 2048,
        })
        .await
        .unwrap_err();
    assert!(
        matches!(refused, HostError::InvalidRequest(_)),
        "{refused:?}"
    );
}
