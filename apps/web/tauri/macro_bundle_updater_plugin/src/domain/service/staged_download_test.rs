use super::{
    ApplyUpdateResult, BundleSource, ENTRYPOINT_NAME, PENDING_BUNDLE_ROOT_FILE, StartupSelection,
    UpdateStatus,
    tests::{
        FakeFs, app_info, bundle_update, cache_dir, seed_bundle, seed_pending_bundle_root,
        seed_persisted_bundle_root, service_with_status_fs_and_embedded_build,
        worker_with_fs_and_native_build,
    },
};
use crate::domain::{
    models::BundleAction,
    ports::{AutoUpdateService, FsRepo},
    startup::BundleRejection,
};

// The desktop app downloads the deployed bundle just before restarting into a
// native update. The new binary rejects the bundle the old one ran, which is
// older than its embedded bundle, and must still start on that download.
#[tokio::test]
async fn pending_download_survives_rejection_of_older_saved_bundle() {
    let fs = FakeFs::default();
    let cache_dir = cache_dir();
    let saved = seed_bundle(&fs, &cache_dir, "1", 10, 0);
    seed_persisted_bundle_root(&fs, &cache_dir, &saved);
    seed_bundle(&fs, &cache_dir, "2", 15, 0);
    let staged = seed_bundle(&fs, &cache_dir, "3", 30, 0);
    seed_pending_bundle_root(&fs, &cache_dir, &staged);
    let (mut service, _start_rx) =
        service_with_status_fs_and_embedded_build(UpdateStatus::Idle, fs.clone(), 20);

    let startup = service.load_bundle_root(&cache_dir, 0).await;

    assert_eq!(startup.selection, StartupSelection::CompletedDownload);
    assert_eq!(startup.rejection, Some(BundleRejection::OlderThanEmbedded));
    assert_eq!(startup.bundle_dirs_removed, 2);
    assert!(!fs.dir_exists(&saved));
    assert!(!fs.dir_exists(cache_dir.join("2")));
    assert!(fs.dir_exists(&staged));
    assert_eq!(
        fs.read_to_string(&cache_dir.join("bundle_root"))
            .await
            .unwrap(),
        "embedded"
    );
    let UpdateStatus::Completed(completed) = service.status().borrow().as_ref().unwrap().clone()
    else {
        panic!("expected completed status");
    };
    assert_eq!(completed.bundle_build, 30);
    assert_eq!(completed.entrypoint, staged.join(ENTRYPOINT_NAME));

    assert_eq!(
        service.apply_update(&cache_dir).await.unwrap(),
        ApplyUpdateResult::ReloadNeeded
    );
    assert_eq!(service.bundle_root_path(), Some(staged.as_path()));
}

#[tokio::test]
async fn unusable_pending_download_is_removed_with_rejected_saved_bundle() {
    let fs = FakeFs::default();
    let cache_dir = cache_dir();
    let saved = seed_bundle(&fs, &cache_dir, "1", 10, 0);
    seed_persisted_bundle_root(&fs, &cache_dir, &saved);
    let staged = seed_bundle(&fs, &cache_dir, "2", 30, 200);
    seed_pending_bundle_root(&fs, &cache_dir, &staged);
    let (mut service, _start_rx) =
        service_with_status_fs_and_embedded_build(UpdateStatus::Idle, fs.clone(), 20);

    let startup = service.load_bundle_root(&cache_dir, 100).await;

    assert_eq!(startup.selection, StartupSelection::Embedded);
    assert!(!fs.dir_exists(&saved));
    assert!(!fs.dir_exists(&staged));
    assert!(!fs.file_exists(cache_dir.join(PENDING_BUNDLE_ROOT_FILE)));
    assert!(matches!(
        service.status().borrow().as_ref().unwrap(),
        UpdateStatus::Idle
    ));
}

#[tokio::test]
async fn pending_download_newer_than_saved_bundle_is_started_on() {
    let fs = FakeFs::default();
    let cache_dir = cache_dir();
    let saved = seed_bundle(&fs, &cache_dir, "1", 25, 0);
    seed_persisted_bundle_root(&fs, &cache_dir, &saved);
    let staged = seed_bundle(&fs, &cache_dir, "2", 30, 0);
    seed_pending_bundle_root(&fs, &cache_dir, &staged);
    let (mut service, _start_rx) =
        service_with_status_fs_and_embedded_build(UpdateStatus::Idle, fs.clone(), 20);

    let startup = service.load_bundle_root(&cache_dir, 0).await;

    assert_eq!(startup.selection, StartupSelection::CompletedDownload);
    assert_eq!(startup.rejection, None);
    assert!(fs.dir_exists(&saved));
    // Until the download is applied, requests still go to the saved bundle.
    assert_eq!(
        service.bundle_routes.active_identity().await,
        BundleSource::ota(25, saved).identity()
    );
    assert!(matches!(
        service.status().borrow().as_ref().unwrap(),
        UpdateStatus::Completed(completed) if completed.entrypoint == staged.join(ENTRYPOINT_NAME)
    ));
}

#[tokio::test]
async fn pending_download_no_newer_than_saved_bundle_is_dropped() {
    let fs = FakeFs::default();
    let cache_dir = cache_dir();
    let saved = seed_bundle(&fs, &cache_dir, "1", 30, 0);
    seed_persisted_bundle_root(&fs, &cache_dir, &saved);
    let staged = seed_bundle(&fs, &cache_dir, "2", 30, 0);
    seed_pending_bundle_root(&fs, &cache_dir, &staged);
    let (mut service, _start_rx) =
        service_with_status_fs_and_embedded_build(UpdateStatus::Idle, fs.clone(), 20);

    let startup = service.load_bundle_root(&cache_dir, 0).await;

    assert_eq!(startup.selection, StartupSelection::SavedOta);
    assert_eq!(service.bundle_root_path(), Some(saved.as_path()));
    assert!(!fs.file_exists(cache_dir.join(PENDING_BUNDLE_ROOT_FILE)));
    assert!(matches!(
        service.status().borrow().as_ref().unwrap(),
        UpdateStatus::Idle
    ));
}

// Startup prefers a pending download to the saved bundle, so a download the
// server stops offering (a rolled-back deploy) must not be started on later.
#[tokio::test]
async fn check_forgets_a_pending_download_the_server_no_longer_offers() {
    let fs = FakeFs::default();
    let cache_dir = cache_dir();
    let staged = seed_bundle(&fs, &cache_dir, "2", 30, 0);
    seed_pending_bundle_root(&fs, &cache_dir, &staged);
    let mut worker = worker_with_fs_and_native_build(fs.clone(), None, cache_dir.clone(), 0);

    let status = worker
        .next_status(UpdateStatus::CheckingForDownload(app_info(0)))
        .await
        .unwrap();

    assert!(matches!(status, UpdateStatus::NoUpdateNeeded));
    assert!(!fs.file_exists(cache_dir.join(PENDING_BUNDLE_ROOT_FILE)));
    // Gone from disk too, so startup's scan for downloads can't restore it.
    assert!(!fs.dir_exists(&staged));
}

#[tokio::test]
async fn forgetting_a_pending_download_keeps_the_saved_bundle_it_names() {
    let fs = FakeFs::default();
    let cache_dir = cache_dir();
    let saved = seed_bundle(&fs, &cache_dir, "1", 25, 0);
    seed_persisted_bundle_root(&fs, &cache_dir, &saved);
    seed_pending_bundle_root(&fs, &cache_dir, &saved);
    let mut worker = worker_with_fs_and_native_build(fs.clone(), None, cache_dir.clone(), 0);

    worker
        .next_status(UpdateStatus::CheckingForDownload(app_info(0)))
        .await
        .unwrap();

    assert!(!fs.file_exists(cache_dir.join(PENDING_BUNDLE_ROOT_FILE)));
    assert!(fs.dir_exists(&saved));
}

#[tokio::test]
async fn reused_download_is_marked_pending_for_the_next_launch() {
    let fs = FakeFs::default();
    let cache_dir = cache_dir();
    let _cached = seed_bundle(&fs, &cache_dir, "2", 30, 0);
    let mut update = bundle_update();
    update.bundle_build = 30;
    let mut worker = worker_with_fs_and_native_build(
        fs.clone(),
        Some(BundleAction::Update(update)),
        cache_dir.clone(),
        0,
    );

    worker
        .next_status(UpdateStatus::CheckingForDownload(app_info(0)))
        .await
        .unwrap();

    assert_eq!(
        fs.read_to_string(&cache_dir.join(PENDING_BUNDLE_ROOT_FILE))
            .await
            .unwrap(),
        "2"
    );
}

#[tokio::test]
async fn check_keeps_a_pending_download_the_server_still_offers() {
    let fs = FakeFs::default();
    let cache_dir = cache_dir();
    let staged = seed_bundle(&fs, &cache_dir, "2", 30, 0);
    seed_pending_bundle_root(&fs, &cache_dir, &staged);
    let mut update = bundle_update();
    update.bundle_build = 30;
    let mut worker = worker_with_fs_and_native_build(
        fs.clone(),
        Some(BundleAction::Update(update)),
        cache_dir.clone(),
        0,
    );

    let status = worker
        .next_status(UpdateStatus::CheckingForDownload(app_info(0)))
        .await
        .unwrap();

    assert!(matches!(status, UpdateStatus::Completed(_)));
    assert!(fs.file_exists(cache_dir.join(PENDING_BUNDLE_ROOT_FILE)));
}

#[tokio::test]
async fn check_forgets_relocated_legacy_pending_download_the_server_no_longer_offers() {
    let fs = FakeFs::default();
    let new_container = std::path::PathBuf::from(
        "/var/mobile/Containers/Data/Application/NEW-UUID/Library/Application Support/com.macro.app.prod/bundle-updates",
    );
    let old_pending = "/var/mobile/Containers/Data/Application/OLD-UUID/Library/Application Support/com.macro.app.prod/bundle-updates/2";
    let staged = seed_bundle(&fs, &new_container, "2", 30, 0);
    fs.write_file(new_container.join(PENDING_BUNDLE_ROOT_FILE), old_pending);
    let mut worker = worker_with_fs_and_native_build(fs.clone(), None, new_container.clone(), 0);

    let status = worker
        .next_status(UpdateStatus::CheckingForDownload(app_info(0)))
        .await
        .unwrap();

    assert!(matches!(status, UpdateStatus::NoUpdateNeeded));
    assert!(!fs.file_exists(new_container.join(PENDING_BUNDLE_ROOT_FILE)));
    assert!(!fs.dir_exists(&staged));
}

#[tokio::test]
async fn check_keeps_relocated_legacy_pending_download_the_server_still_offers() {
    let fs = FakeFs::default();
    let new_container = std::path::PathBuf::from(
        "/var/mobile/Containers/Data/Application/NEW-UUID/Library/Application Support/com.macro.app.prod/bundle-updates",
    );
    let old_pending = "/var/mobile/Containers/Data/Application/OLD-UUID/Library/Application Support/com.macro.app.prod/bundle-updates/2";
    let staged = seed_bundle(&fs, &new_container, "2", 30, 0);
    fs.write_file(new_container.join(PENDING_BUNDLE_ROOT_FILE), old_pending);
    let mut update = bundle_update();
    update.bundle_build = 30;
    let mut worker = worker_with_fs_and_native_build(
        fs.clone(),
        Some(BundleAction::Update(update)),
        new_container.clone(),
        0,
    );

    let status = worker
        .next_status(UpdateStatus::CheckingForDownload(app_info(0)))
        .await
        .unwrap();

    assert!(matches!(status, UpdateStatus::Completed(_)));
    assert!(fs.file_exists(new_container.join(PENDING_BUNDLE_ROOT_FILE)));
    assert!(fs.dir_exists(&staged));
}
