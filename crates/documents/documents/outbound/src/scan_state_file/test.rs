use super::*;
use documents_core::released_attachments::orphans::ScanCounts;

/// A path of its own under the system temp directory, removed on drop.
struct TempPath(PathBuf);

impl TempPath {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("orphan-scan-{}.json", uuid::Uuid::now_v7())))
    }
}

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let mut lock = self.0.as_os_str().to_os_string();
        lock.push(".lock");
        let _ = std::fs::remove_file(lock);
    }
}

#[tokio::test]
async fn saved_progress_loads_back_and_replaces_the_previous_save() {
    let path = TempPath::new();
    let file = ScanStateFile::new(path.0.clone(), "dev".to_owned());
    assert!(file.load().expect("load").is_none());

    let first = ScanProgress::start(true, None);
    let second = ScanProgress {
        apply: true,
        after: Some("0d000000-0000-0000-0000-000000000007".to_string()),
        pages: 12,
        finished: false,
        counts: ScanCounts {
            orphans: 40,
            mailbox_gone: 30,
            thread_gone: 10,
            enqueued: 39,
            already_queued: 1,
            ..ScanCounts::default()
        },
    };
    file.save(&first).await.expect("save first");
    file.save(&second).await.expect("save second");

    assert_eq!(file.load().expect("load"), Some(second));
}

#[test]
fn lock_covers_the_checkpoint_path_across_deployments() {
    let path = TempPath::new();
    let dev = ScanStateFile::new(path.0.clone(), "dev".to_owned());
    let prod = ScanStateFile::new(path.0.clone(), "prod".to_owned());
    let lock = dev.try_lock().expect("acquire checkpoint");
    assert!(matches!(prod.try_lock(), Err(ScanStateFileError::InUse(_))));
    drop(lock);
    assert!(prod.try_lock().is_ok());
}

#[test]
fn a_file_that_is_not_scan_progress_is_refused() {
    let path = TempPath::new();
    std::fs::write(&path.0, b"{\"cursor\": 3}").expect("write");

    let loaded = ScanStateFile::new(path.0.clone(), "dev".to_owned()).load();

    assert!(matches!(loaded, Err(ScanStateFileError::Invalid { .. })));
}

#[tokio::test]
async fn refuses_checkpoints_without_the_selected_environment() {
    let path = TempPath::new();
    let progress = ScanProgress::start(true, Some("entity".to_owned()));
    let dev = ScanStateFile::new(path.0.clone(), "dev".to_owned());
    let prod = ScanStateFile::new(path.0.clone(), "prod".to_owned());
    dev.save(&progress).await.expect("save dev checkpoint");

    assert!(matches!(
        prod.load(),
        Err(ScanStateFileError::WrongEnvironment { .. })
    ));

    let legacy = serde_json::to_vec(&progress).expect("legacy state");
    std::fs::write(&path.0, legacy).expect("write legacy state");
    assert!(matches!(
        dev.load(),
        Err(ScanStateFileError::WrongEnvironment { .. })
    ));
    assert!(matches!(
        prod.load(),
        Err(ScanStateFileError::WrongEnvironment { .. })
    ));
}

#[test]
fn refuses_directory_and_missing_parent() {
    let missing = TempPath::new();
    for path in [std::env::temp_dir(), missing.0.join("checkpoint.json")] {
        assert!(matches!(
            ScanStateFile::new(path, "dev".to_owned()).load(),
            Err(ScanStateFileError::InvalidPath(_))
        ));
    }
}
