use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use super::*;

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .expect("capture lock")
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("expand-eval-corpus-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn trace_subscriber_emits_only_cli_target_events_to_diagnostics() {
    let stderr = Captured::default();
    let writer = stderr.clone();
    let subscriber = subscriber(
        "expand_eval_corpus",
        EnvFilter::new("trace,agent_loop=trace,reqwest=trace,http=trace"),
        move || writer.clone(),
    );

    tracing::subscriber::with_default(subscriber, || {
        tracing::trace!(target: "expand_eval_corpus::inbound", "visible cli event");
        tracing::error!(target: "agent_loop", "hidden model sdk event");
        tracing::error!(target: "reqwest::connect", "hidden http client event");
        tracing::error!(target: "http", "hidden header event");
        tracing::error!(target: "expand_eval_corpus_extra", "hidden look-alike event");
    });

    let diagnostics = stderr.0.lock().expect("capture lock");
    let text = std::str::from_utf8(&diagnostics).expect("UTF-8 diagnostics");
    assert!(text.contains("visible cli event"));
    assert!(!text.contains("hidden"));
}

#[test]
fn fs_file_store_round_trips_bytes_and_reports_missing_files() {
    let dir = TempDir::new();
    let path = dir.0.join("corpus.json");
    let store = FsFileStore;

    store
        .write(&path, br#"{"tasks":[],"pairs":[]}"#)
        .expect("write fixture");
    let bytes = store.read(&path).expect("read fixture");
    assert_eq!(bytes, br#"{"tasks":[],"pairs":[]}"#);

    let missing = dir.0.join("missing.json");
    let err = store.read(&missing).expect_err("missing file errors");
    assert!(err.to_string().contains("missing.json"));
}
