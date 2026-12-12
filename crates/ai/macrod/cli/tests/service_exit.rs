//! `macrod service` must exit as soon as it fails, even while its embedder
//! still holds stdin open: the desktop supervisor restarts it only once its
//! stdout closes, which happens only when the process is gone.

use std::process::Stdio;
use std::time::Duration;

const EXIT_DEADLINE: Duration = Duration::from_secs(10);

#[tokio::test]
async fn fatal_service_error_exits_with_stdin_held_open() {
    // `tokio::select!` polls its branches in random order, so the stdin read
    // that used to keep the runtime alive starts on some runs only. Several
    // runs make a lingering process all but certain to show.
    for _ in 0..6 {
        let home = tempfile::tempdir().expect("temporary home");
        let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_macrod"))
            .arg("service")
            .arg("--config")
            .arg(home.path().join("missing.toml"))
            .env("HOME", home.path())
            .env_remove("OTEL_EXPORTER_OTLP_ENDPOINT")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .expect("spawn macrod service");
        // Held, never written or closed, like an embedder that is still alive.
        let _stdin = child.stdin.take();

        let status = tokio::time::timeout(EXIT_DEADLINE, child.wait())
            .await
            .expect("macrod service kept running after a fatal error")
            .expect("wait for macrod service");
        assert_eq!(status.code(), Some(1), "a fatal error exits with status 1");
    }
}
