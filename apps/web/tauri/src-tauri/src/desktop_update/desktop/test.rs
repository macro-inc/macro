use super::download::{COMPLETE, PARTIAL, RECORD};
use super::*;
use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const ARTIFACT: &str = include_str!("test/fixtures/update.txt");

/// What the fixture server answers for the artifact.
#[derive(Clone, Copy)]
enum Serve {
    /// The signed artifact, honoring `Range` requests.
    Signed,
    /// The signed artifact, always whole, as a server without range support.
    SignedWhole,
    /// Bytes that don't match the signature.
    Tampered,
    /// The first 10 bytes of the signed artifact, then the connection closes
    /// before the declared length.
    Cut,
    /// A feed whose only build is for another platform, as the Windows app
    /// finds while Windows releases are unpublished.
    OtherPlatform,
}

struct Run {
    result: Result<bool, CheckError>,
    status: Status,
    outcomes: Vec<Outcome>,
    /// The first byte each artifact request asked for.
    artifact_requests: Vec<u64>,
    store: Store,
    signature: String,
}

/// Exercises the actual pinned updater's HTTP and version handling, and the
/// store's download, resume and signature check, against a local server.
async fn check_fixture(directory: &Path, version: &str, serve: Serve) -> Run {
    check_again(
        &Coordinator::new(true, "1.0.0".into()),
        directory,
        version,
        serve,
    )
    .await
}

/// `check_fixture` on a coordinator an earlier check left in its state, as
/// the update loop's next check finds it.
async fn check_again(
    coordinator: &Coordinator,
    directory: &Path,
    version: &str,
    serve: Serve,
) -> Run {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let signature = include_str!("test/fixtures/update.txt.sig")
        .trim()
        .to_string();
    let build = serde_json::json!({
        "url": format!("http://{address}/artifact"),
        "signature": signature,
    });
    let manifest = match serve {
        Serve::OtherPlatform => serde_json::json!({
            "version": version,
            "platforms": { "other-os-x86_64": build },
        }),
        Serve::Signed | Serve::SignedWhole | Serve::Tampered | Serve::Cut => serde_json::json!({
            "version": version,
            "url": build["url"],
            "signature": build["signature"],
        }),
    }
    .to_string();
    let artifact_requests = Arc::new(Mutex::new(Vec::new()));
    let requests = artifact_requests.clone();
    let server = tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0; 4096];
            let size = stream.read(&mut request).await.unwrap();
            let request = String::from_utf8_lossy(&request[..size]).to_lowercase();
            let response = if request.starts_with("get /artifact ") {
                let start = request
                    .lines()
                    .find_map(|line| line.strip_prefix("range: bytes="))
                    .and_then(|range| range.trim_end().trim_end_matches('-').parse::<usize>().ok())
                    .unwrap_or(0);
                requests.lock().unwrap().push(start as u64);
                match serve {
                    Serve::Signed if start >= ARTIFACT.len() => format!(
                        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        ARTIFACT.len()
                    ),
                    Serve::Signed if start > 0 => format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{}/{}\r\nConnection: close\r\n\r\n{}",
                        ARTIFACT.len() - start,
                        ARTIFACT.len() - 1,
                        ARTIFACT.len(),
                        &ARTIFACT[start..]
                    ),
                    Serve::Signed | Serve::SignedWhole | Serve::OtherPlatform => format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ARTIFACT}",
                        ARTIFACT.len()
                    ),
                    Serve::Cut => format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        ARTIFACT.len(),
                        &ARTIFACT[..10]
                    ),
                    Serve::Tampered => "HTTP/1.1 200 OK\r\nContent-Length: 17\r\nConnection: close\r\n\r\ntampered artifact".to_string(),
                }
            } else {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{manifest}",
                    manifest.len()
                )
            };
            stream.write_all(response.as_bytes()).await.unwrap();
        }
    });
    let pubkey = include_str!("test/fixtures/updater.pub").trim();
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context.config_mut().plugins.0.insert(
        "updater".into(),
        serde_json::json!({
            "pubkey": pubkey,
            "endpoints": [format!("http://{address}/latest.json")],
            "dangerousInsecureTransportProtocol": true,
        }),
    );
    let app = tauri::test::mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .unwrap();
    let store = Store::new(directory.to_path_buf(), pubkey.into());
    let result = check(
        app.handle(),
        coordinator,
        &store,
        &Timing::start(CheckTrigger::Launch),
    )
    .await;
    let status = coordinator.state.lock().unwrap().status.clone();
    let reports = coordinator.reports.lock().unwrap().take();
    assert!(
        reports
            .iter()
            .all(|report| report.current_version == "1.0.0")
    );
    server.abort();
    let artifact_requests = artifact_requests.lock().unwrap().clone();
    Run {
        result,
        status,
        outcomes: reports.into_iter().map(|report| report.outcome).collect(),
        artifact_requests,
        store,
        signature,
    }
}

/// The download report a ready run ends with.
fn downloaded(run: &Run) -> (u64, u64) {
    let [
        found,
        Outcome::Downloaded {
            target_version,
            download_bytes,
            resumed_bytes,
            ..
        },
    ] = run.outcomes.as_slice()
    else {
        panic!("unexpected outcomes {:?}", run.outcomes);
    };
    assert_eq!(
        found,
        &Outcome::UpdateFound {
            target_version: "99.0.0".into()
        }
    );
    assert_eq!(target_version, "99.0.0");
    assert_eq!(
        run.status,
        Status::Ready {
            version: "99.0.0".into()
        }
    );
    (*download_bytes, *resumed_bytes)
}

/// Leaves the first `kept` bytes of a finished download as a partial one, as
/// if the app quit mid-download.
fn interrupt(directory: &Path, kept: u64) {
    std::fs::rename(directory.join(COMPLETE), directory.join(PARTIAL)).unwrap();
    std::fs::File::options()
        .write(true)
        .open(directory.join(PARTIAL))
        .unwrap()
        .set_len(kept)
        .unwrap();
}

#[tokio::test]
async fn a_verified_download_becomes_ready_and_is_saved() {
    let directory = tempfile::tempdir().unwrap();
    let run = check_fixture(directory.path(), "99.0.0", Serve::Signed).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(downloaded(&run), (ARTIFACT.len() as u64, 0));
    assert_eq!(run.artifact_requests, [0]);
    assert_eq!(
        std::fs::read_to_string(directory.path().join(COMPLETE)).unwrap(),
        ARTIFACT
    );
}

#[tokio::test]
async fn an_interrupted_download_resumes_where_it_stopped() {
    let directory = tempfile::tempdir().unwrap();
    check_fixture(directory.path(), "99.0.0", Serve::Signed).await;
    interrupt(directory.path(), 10);

    let run = check_fixture(directory.path(), "99.0.0", Serve::Signed).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(run.artifact_requests, [10]);
    assert_eq!(downloaded(&run), (ARTIFACT.len() as u64, 10));
}

#[tokio::test]
async fn a_failed_transfer_keeps_its_bytes_for_the_next_attempt() {
    let directory = tempfile::tempdir().unwrap();
    let run = check_fixture(directory.path(), "99.0.0", Serve::Cut).await;
    assert!(matches!(run.result, Err(CheckError::Download { .. })));
    assert_eq!(
        std::fs::read_to_string(directory.path().join(PARTIAL)).unwrap(),
        &ARTIFACT[..10]
    );
    assert!(directory.path().join(RECORD).exists());
    assert!(!directory.path().join(COMPLETE).exists());

    let run = check_fixture(directory.path(), "99.0.0", Serve::Signed).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(run.artifact_requests, [10]);
    assert_eq!(downloaded(&run), (ARTIFACT.len() as u64, 10));
}

#[tokio::test]
async fn a_download_stopped_before_it_was_marked_complete_becomes_ready() {
    let directory = tempfile::tempdir().unwrap();
    check_fixture(directory.path(), "99.0.0", Serve::Signed).await;
    interrupt(directory.path(), ARTIFACT.len() as u64);

    let run = check_fixture(directory.path(), "99.0.0", Serve::Signed).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(run.artifact_requests, [ARTIFACT.len() as u64]);
    assert_eq!(
        downloaded(&run),
        (ARTIFACT.len() as u64, ARTIFACT.len() as u64)
    );
}

#[tokio::test]
async fn a_server_ignoring_the_range_replaces_the_saved_bytes() {
    let directory = tempfile::tempdir().unwrap();
    check_fixture(directory.path(), "99.0.0", Serve::Signed).await;
    interrupt(directory.path(), 10);
    // Saved bytes that a whole response must not be appended to.
    std::fs::write(directory.path().join(PARTIAL), "0123456789").unwrap();

    let run = check_fixture(directory.path(), "99.0.0", Serve::SignedWhole).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(run.artifact_requests, [10]);
    assert_eq!(downloaded(&run), (ARTIFACT.len() as u64, 0));
}

#[tokio::test]
async fn a_saved_download_is_reused_without_downloading() {
    let directory = tempfile::tempdir().unwrap();
    check_fixture(directory.path(), "99.0.0", Serve::Signed).await;

    let run = check_fixture(directory.path(), "99.0.0", Serve::Tampered).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert!(run.artifact_requests.is_empty());
    assert_eq!(
        downloaded(&run),
        (ARTIFACT.len() as u64, ARTIFACT.len() as u64)
    );
}

#[tokio::test]
async fn a_newer_update_replaces_the_saved_download() {
    let directory = tempfile::tempdir().unwrap();
    check_fixture(directory.path(), "98.0.0", Serve::Signed).await;
    interrupt(directory.path(), 10);

    let run = check_fixture(directory.path(), "99.0.0", Serve::Signed).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(run.artifact_requests, [0]);
    assert_eq!(downloaded(&run), (ARTIFACT.len() as u64, 0));
    assert!(
        std::fs::read_to_string(directory.path().join(RECORD))
            .unwrap()
            .contains("99.0.0")
    );
}

#[tokio::test]
async fn a_ready_update_is_replaced_when_a_newer_release_ships() {
    let directory = tempfile::tempdir().unwrap();
    let coordinator = Coordinator::new(true, "1.0.0".into());
    check_again(&coordinator, directory.path(), "98.0.0", Serve::Signed).await;

    let run = check_again(&coordinator, directory.path(), "99.0.0", Serve::Signed).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(run.artifact_requests, [0]);
    assert_eq!(downloaded(&run), (ARTIFACT.len() as u64, 0));
    assert!(run.store.read_verified(&run.signature).is_ok());
    assert!(
        std::fs::read_to_string(directory.path().join(RECORD))
            .unwrap()
            .contains("99.0.0")
    );
    let staging = directory.path().join("next");
    for name in [COMPLETE, PARTIAL, RECORD] {
        assert!(!staging.join(name).exists(), "staged {name} kept");
    }
    let mut state = coordinator.state.lock().unwrap();
    assert_eq!(
        state
            .begin_install()
            .map(|download| download.update.version),
        Some("99.0.0".into())
    );
}

#[tokio::test]
async fn a_newer_release_replacing_a_retried_update_is_offered_as_new() {
    let directory = tempfile::tempdir().unwrap();
    let coordinator = Coordinator::new(true, "1.0.0".into());
    coordinator.state.lock().unwrap().failed_install_version = Some("98.0.0".into());
    check_again(&coordinator, directory.path(), "98.0.0", Serve::Signed).await;
    assert_eq!(
        coordinator
            .state
            .lock()
            .unwrap()
            .snapshot()
            .failed_install_version
            .as_deref(),
        Some("98.0.0")
    );

    let run = check_again(&coordinator, directory.path(), "99.0.0", Serve::Signed).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    let snapshot = coordinator.state.lock().unwrap().snapshot();
    assert_eq!(
        snapshot.status,
        Status::Ready {
            version: "99.0.0".into()
        }
    );
    assert_eq!(snapshot.failed_install_version, None);
}

#[tokio::test]
async fn a_failed_newer_download_keeps_the_ready_update() {
    let directory = tempfile::tempdir().unwrap();
    let coordinator = Coordinator::new(true, "1.0.0".into());
    check_again(&coordinator, directory.path(), "98.0.0", Serve::Signed).await;

    let run = check_again(&coordinator, directory.path(), "99.0.0", Serve::Cut).await;
    assert!(matches!(run.result, Err(CheckError::Download { .. })));
    // The update loop's failure handling, which must leave it ready.
    assert!(!coordinator.state.lock().unwrap().fail("offline".into()));
    assert_eq!(
        run.status,
        Status::Ready {
            version: "98.0.0".into()
        }
    );
    assert!(run.store.read_verified(&run.signature).is_ok());
    let mut state = coordinator.state.lock().unwrap();
    assert_eq!(
        state
            .begin_install()
            .map(|download| download.update.version),
        Some("98.0.0".into())
    );
}

#[tokio::test]
async fn a_feed_rolled_back_below_the_ready_update_keeps_it() {
    let directory = tempfile::tempdir().unwrap();
    let coordinator = Coordinator::new(true, "1.0.0".into());
    check_again(&coordinator, directory.path(), "99.0.0", Serve::Signed).await;

    for offered in ["98.0.0", "0.0.0"] {
        let run = check_again(&coordinator, directory.path(), offered, Serve::Signed).await;
        assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
        assert_eq!(
            run.status,
            Status::Ready {
                version: "99.0.0".into()
            }
        );
        assert!(run.outcomes.is_empty());
        assert!(run.artifact_requests.is_empty());
        assert!(run.store.read_verified(&run.signature).is_ok());
    }
}

#[tokio::test]
async fn a_ready_update_offered_again_stays_ready() {
    let directory = tempfile::tempdir().unwrap();
    let coordinator = Coordinator::new(true, "1.0.0".into());
    check_again(&coordinator, directory.path(), "99.0.0", Serve::Signed).await;

    let run = check_again(&coordinator, directory.path(), "99.0.0", Serve::Tampered).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(
        run.status,
        Status::Ready {
            version: "99.0.0".into()
        }
    );
    assert!(run.outcomes.is_empty());
    assert!(run.artifact_requests.is_empty());
    assert!(run.store.read_verified(&run.signature).is_ok());
    assert!(coordinator.state.lock().unwrap().begin_install().is_some());
}

#[tokio::test]
async fn tampered_download_never_becomes_ready_or_stays_saved() {
    let directory = tempfile::tempdir().unwrap();
    let run = check_fixture(directory.path(), "99.0.0", Serve::Tampered).await;
    assert!(!matches!(run.status, Status::Ready { .. }));
    assert_eq!(
        run.outcomes,
        [Outcome::UpdateFound {
            target_version: "99.0.0".into()
        }]
    );
    let Outcome::DownloadFailed {
        target_version,
        failure,
        consecutive_failures,
        ..
    } = run.result.unwrap_err().outcome(3)
    else {
        panic!("expected a download failure");
    };
    assert_eq!(target_version, "99.0.0");
    assert_eq!(failure, Failure::new(FailureKind::Signature));
    assert_eq!(consecutive_failures, 3);
    for name in [COMPLETE, PARTIAL, RECORD] {
        assert!(!directory.path().join(name).exists(), "{name} kept");
    }
}

#[tokio::test]
async fn a_saved_download_changed_after_it_was_ready_does_not_install() {
    let directory = tempfile::tempdir().unwrap();
    let run = check_fixture(directory.path(), "99.0.0", Serve::Signed).await;
    assert!(run.store.read_verified(&run.signature).is_ok());

    std::fs::write(directory.path().join(COMPLETE), "tampered artifact").unwrap();
    let error = run.store.read_verified(&run.signature).unwrap_err();
    assert_eq!(Failure::from(&error), Failure::new(FailureKind::Signature));
    assert!(!directory.path().join(COMPLETE).exists());
}

#[tokio::test]
async fn older_releases_are_not_downloaded_and_clear_saved_downloads() {
    let directory = tempfile::tempdir().unwrap();
    check_fixture(directory.path(), "99.0.0", Serve::Signed).await;

    let run = check_fixture(directory.path(), "0.0.0", Serve::Signed).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(run.status, Status::Idle);
    assert_eq!(run.outcomes, [Outcome::UpToDate]);
    assert!(run.artifact_requests.is_empty());
    for name in [COMPLETE, PARTIAL, RECORD] {
        assert!(!directory.path().join(name).exists(), "{name} kept");
    }
}

#[tokio::test]
async fn a_feed_without_this_platform_offers_nothing() {
    // The updater refuses a feed without this platform before comparing
    // versions, so an app on the feed's own version must stay up to date too.
    for version in ["1.0.0", "99.0.0"] {
        let directory = tempfile::tempdir().unwrap();
        let run = check_fixture(directory.path(), version, Serve::OtherPlatform).await;
        assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
        assert_eq!(run.status, Status::Idle);
        assert_eq!(run.outcomes, [Outcome::PlatformMissing]);
        assert!(run.artifact_requests.is_empty());
    }
}

#[tokio::test]
async fn a_saved_partial_download_is_kept_when_the_feed_drops_this_platform() {
    let directory = tempfile::tempdir().unwrap();
    // The next launch, after a download that was cut off.
    check_fixture(directory.path(), "99.0.0", Serve::Cut).await;
    assert!(directory.path().join(PARTIAL).exists());

    let run = check_fixture(directory.path(), "99.0.0", Serve::OtherPlatform).await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(run.status, Status::Idle);
    assert_eq!(run.outcomes, [Outcome::PlatformMissing]);
    assert!(directory.path().join(PARTIAL).exists());
}

#[tokio::test]
async fn a_ready_update_stays_ready_when_the_feed_drops_this_platform() {
    let directory = tempfile::tempdir().unwrap();
    let coordinator = Coordinator::new(true, "1.0.0".into());
    check_again(&coordinator, directory.path(), "99.0.0", Serve::Signed).await;

    let run = check_again(
        &coordinator,
        directory.path(),
        "100.0.0",
        Serve::OtherPlatform,
    )
    .await;
    assert!(matches!(run.result, Ok(true)), "{:?}", run.result);
    assert_eq!(
        run.status,
        Status::Ready {
            version: "99.0.0".into()
        }
    );
    assert_eq!(run.outcomes, [Outcome::PlatformMissing]);
    assert!(directory.path().join(COMPLETE).exists());
}

#[test]
fn releases_for_a_newer_os_are_unsupported() {
    let target = tauri_plugin_updater::target().unwrap();
    let feed = |entry: serde_json::Value| serde_json::json!({ "platforms": { target.clone(): entry, "other-arch": {} } });
    let minimum = feed(serde_json::json!({ "minimumSystemVersion": "13.0" }));
    assert_eq!(
        unsupported_minimum(&minimum, Some([12, 7, 6])),
        Some("13.0".into())
    );
    assert_eq!(unsupported_minimum(&minimum, Some([13, 0, 0])), None);
    assert_eq!(unsupported_minimum(&minimum, Some([26, 1, 0])), None);
    assert_eq!(unsupported_minimum(&minimum, None), None);
    assert_eq!(
        unsupported_minimum(&feed(serde_json::json!({})), Some([6, 12, 0])),
        None
    );

    for minimum in ["13.x", "13.0.0.1", ""] {
        let feed = feed(serde_json::json!({ "minimumSystemVersion": minimum }));
        assert_eq!(
            unsupported_minimum(&feed, Some([26, 1, 0])),
            Some(minimum.into())
        );
    }
}

#[test]
fn a_launch_after_a_failed_install_offers_to_try_again() {
    let path = std::env::temp_dir()
        .join(format!("macro-native-update-{}", uuid::Uuid::new_v4()))
        .join("pending-install.json");
    PendingInstall {
        from_version: "2026.1106.1".into(),
        target_version: "2026.1119.1".into(),
        trigger: Trigger::Restart,
        started_at_ms: 1_700_000_000_000,
        failure: Some(Failure::new(FailureKind::Authentication)),
    }
    .write(&path)
    .unwrap();
    let coordinator = Coordinator::new(true, "2026.1106.1".into());
    let report = coordinator.take_pending_install(&path).unwrap();
    assert!(matches!(report.outcome, Outcome::InstallFailed { .. }));

    // The failure outlasts the check that downloads the update again.
    let mut state = coordinator.state.lock().unwrap();
    assert!(state.begin_check());
    assert_eq!(
        state.snapshot().failed_install_version.as_deref(),
        Some("2026.1119.1")
    );
}

#[test]
fn a_launch_on_the_installed_update_offers_nothing_to_retry() {
    let path = std::env::temp_dir()
        .join(format!("macro-native-update-{}", uuid::Uuid::new_v4()))
        .join("pending-install.json");
    PendingInstall {
        from_version: "2026.1106.1".into(),
        target_version: "2026.1119.1".into(),
        trigger: Trigger::Quit,
        started_at_ms: 1_700_000_000_000,
        failure: None,
    }
    .write(&path)
    .unwrap();
    let coordinator = Coordinator::new(true, "2026.1119.1".into());
    let report = coordinator.take_pending_install(&path).unwrap();
    assert!(matches!(report.outcome, Outcome::Installed { .. }));
    assert_eq!(
        coordinator
            .state
            .lock()
            .unwrap()
            .snapshot()
            .failed_install_version,
        None
    );
}

/// A wall clock that follows Tokio's paused clock, plus `asleep` once Tokio's
/// clock passes `falls_asleep_after`: the time a computer spent asleep, which
/// the monotonic clock never sees.
fn wall_clock(falls_asleep_after: Duration, asleep: Duration) -> impl Fn() -> SystemTime {
    let start = tokio::time::Instant::now();
    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    move || {
        let awake = start.elapsed();
        base + awake
            + if awake >= falls_asleep_after {
                asleep
            } else {
                Duration::ZERO
            }
    }
}

const NEVER: Duration = Duration::MAX;

#[tokio::test(start_paused = true)]
async fn the_timer_checks_after_six_hours_awake() {
    let coordinator = Coordinator::new(true, "1.0.0".into());
    let wall = wall_clock(NEVER, Duration::ZERO);
    let due = wall() + CHECK_INTERVAL;
    let started = tokio::time::Instant::now();
    let trigger = wait_for_check(&coordinator, due, CheckTrigger::Timer, wall).await;
    assert_eq!(trigger, CheckTrigger::Timer);
    assert_eq!(started.elapsed(), CHECK_INTERVAL);
}

#[tokio::test(start_paused = true)]
async fn a_check_that_came_due_during_sleep_runs_within_a_minute_of_waking() {
    let coordinator = Coordinator::new(true, "1.0.0".into());
    // Ten minutes after the last check, the computer sleeps for seven hours.
    let wall = wall_clock(
        Duration::from_secs(10 * 60),
        Duration::from_secs(7 * 60 * 60),
    );
    let due = wall() + CHECK_INTERVAL;
    let started = tokio::time::Instant::now();
    let trigger = wait_for_check(&coordinator, due, CheckTrigger::Timer, wall).await;
    assert_eq!(trigger, CheckTrigger::Wake);
    assert!(started.elapsed() <= Duration::from_secs(11 * 60));
}

#[tokio::test(start_paused = true)]
async fn a_short_sleep_leaves_the_check_on_its_timer() {
    let coordinator = Coordinator::new(true, "1.0.0".into());
    // An hour asleep doesn't reach the six-hour mark; the timer does, later.
    let wall = wall_clock(Duration::from_secs(10 * 60), Duration::from_secs(60 * 60));
    let due = wall() + CHECK_INTERVAL;
    let started = tokio::time::Instant::now();
    let trigger = wait_for_check(&coordinator, due, CheckTrigger::Timer, wall).await;
    // The time asleep counted, so the check ran an hour earlier in awake
    // time, but on its timer: it didn't come due during the sleep.
    assert_eq!(trigger, CheckTrigger::Timer);
    assert_eq!(
        started.elapsed(),
        CHECK_INTERVAL - Duration::from_secs(60 * 60)
    );
}

#[tokio::test(start_paused = true)]
async fn a_retry_stays_a_retry_after_sleep() {
    let coordinator = Coordinator::new(true, "1.0.0".into());
    let wall = wall_clock(Duration::from_secs(30), Duration::from_secs(60 * 60));
    let due = wall() + Duration::from_secs(120);
    let trigger = wait_for_check(&coordinator, due, CheckTrigger::Retry, wall).await;
    assert_eq!(trigger, CheckTrigger::Retry);
}

#[tokio::test(start_paused = true)]
async fn a_request_ends_the_wait_and_names_the_check() {
    let coordinator = Coordinator::new(true, "1.0.0".into());
    let wall = wall_clock(NEVER, Duration::ZERO);
    let due = wall() + CHECK_INTERVAL;
    coordinator.request(CheckTrigger::Focus);
    coordinator.request(CheckTrigger::BundleRequired);
    let started = tokio::time::Instant::now();
    let trigger = wait_for_check(&coordinator, due, CheckTrigger::Timer, wall).await;
    assert_eq!(trigger, CheckTrigger::Focus);
    assert_eq!(started.elapsed(), Duration::ZERO);
    assert_eq!(coordinator.take_request(), None);
}

#[test]
fn focus_checks_only_six_hours_after_the_last_check() {
    let coordinator = Coordinator::new(true, "1.0.0".into());
    let last = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    // Before the launch check starts, focus has nothing to catch up on.
    assert!(!coordinator.focus_check_due(last + CHECK_INTERVAL));
    coordinator.record_check(last);
    assert!(!coordinator.focus_check_due(last + Duration::from_secs(5 * 60 * 60)));
    assert!(coordinator.focus_check_due(last + CHECK_INTERVAL));
    // A clock set back puts the last check in the future: check, and start over.
    assert!(coordinator.focus_check_due(last - Duration::from_secs(60)));
}

#[tokio::test(start_paused = true)]
async fn a_request_during_the_check_names_a_check_already_due() {
    let coordinator = Coordinator::new(true, "1.0.0".into());
    let wall = wall_clock(NEVER, Duration::ZERO);
    // The retry is due by the time the wait starts, and focus asked meanwhile.
    let due = wall();
    coordinator.request(CheckTrigger::Focus);
    let trigger = wait_for_check(&coordinator, due, CheckTrigger::Retry, &wall).await;
    assert_eq!(trigger, CheckTrigger::Focus);
    // Nothing is left to start a second check.
    let next = wait_for_check(
        &coordinator,
        wall() + Duration::from_secs(60),
        CheckTrigger::Retry,
        &wall,
    )
    .await;
    assert_eq!(next, CheckTrigger::Retry);
}

#[tokio::test(start_paused = true)]
async fn a_wake_with_no_request_left_keeps_waiting() {
    let coordinator = Coordinator::new(true, "1.0.0".into());
    let wall = wall_clock(NEVER, Duration::ZERO);
    let due = wall() + Duration::from_secs(5 * 60);
    // A request taken by the last wait, whose wake is still stored.
    coordinator.request(CheckTrigger::Focus);
    coordinator.take_request();
    let started = tokio::time::Instant::now();
    let trigger = wait_for_check(&coordinator, due, CheckTrigger::Timer, &wall).await;
    assert_eq!(trigger, CheckTrigger::Timer);
    assert_eq!(started.elapsed(), Duration::from_secs(5 * 60));
}
