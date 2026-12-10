use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use macro_env::Environment;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

use crate::core::{ScanArtifactStore as _, TargetRefusal, parse_postgres_url};

use super::*;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "find_used_sfs_ids_outbound_{label}_{}",
            Uuid::now_v7()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Clone, Default)]
struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

struct BufferWriter(Arc<Mutex<Vec<u8>>>);

impl io::Write for BufferWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("lock buffer").extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for SharedBuffer {
    type Writer = BufferWriter;

    fn make_writer(&'a self) -> Self::Writer {
        BufferWriter(Arc::clone(&self.0))
    }
}

#[test]
fn build_postgres_options_uses_validated_fields_and_always_enables_read_only() {
    let target = parse_postgres_url(
        Environment::Local,
        "postgres://localuser:secret@127.0.0.1:5439/macrodb?sslmode=disable",
    )
    .expect("valid local target");

    let options = build_postgres_options(&target);
    assert_eq!(options.get_host(), "127.0.0.1");
    assert_eq!(options.get_port(), 5439);
    assert_eq!(options.get_database(), Some("macrodb"));
    assert_eq!(options.get_username(), "localuser");

    let debug = format!("{options:?}");
    assert!(
        debug.contains("default_transaction_read_only=on"),
        "{debug}"
    );
}

#[test]
fn raw_env_config_debug_redacts_database_url() {
    let raw = RawEnvConfig {
        database_url: Some("postgres://admin:secret-db-pass@127.0.0.1:5432/macrodb".to_owned()),
        sfs_domain: Some("localhost:8100".to_owned()),
        ..Default::default()
    };

    let debug = format!("{raw:?}");
    assert!(!debug.contains("secret-db-pass"), "{debug}");
    assert!(debug.contains("has_database_url: true"), "{debug}");
}

#[test]
fn subscriber_filters_out_non_cli_targets_even_under_trace() {
    let buffer = SharedBuffer::default();
    let sub = subscriber(EnvFilter::new("trace"), buffer.clone());

    tracing::subscriber::with_default(sub, || {
        tracing::info!(target: "find_used_sfs_ids::test", "cli diagnostic event");
        tracing::trace!(target: "sqlx::query", "postgres://user:secret@db.example.com/macrodb");
        tracing::trace!(target: "sqlx::postgres", "<html>secret email body</html>");
    });

    let output = String::from_utf8(buffer.0.lock().expect("lock buffer").clone()).expect("utf-8");
    assert!(output.contains("cli diagnostic event"), "{output}");
    assert!(!output.contains("secret"), "{output}");
    assert!(!output.contains("sqlx"), "{output}");
}

#[test]
fn preflight_enforces_overwrite_and_refuses_live_and_dangling_symlinks() {
    let dir = TempDir::new("preflight");
    let msg_path = dir.join("message_ids.txt");
    let used_path = dir.join("used_sfs_uuids.txt");
    let proc_path = dir.join("message_ids.processed");

    // Missing output file succeeds without --overwrite.
    let state = validate_output_paths_preflight(&msg_path, &used_path, &proc_path, false)
        .expect("preflight io");
    assert!(matches!(state, Ok(false)));

    // Existing regular output file refuses without --overwrite, allows with --overwrite.
    fs::write(&used_path, "").expect("create used file");
    let refused = validate_output_paths_preflight(&msg_path, &used_path, &proc_path, false)
        .expect("preflight io");
    assert!(matches!(refused, Err(TargetRefusal::OutputFileExists)));

    let allowed = validate_output_paths_preflight(&msg_path, &used_path, &proc_path, true)
        .expect("preflight io");
    assert!(matches!(allowed, Ok(true)));

    // Directory on output path is refused even with --overwrite.
    let dir_output = dir.join("dir_output");
    fs::create_dir(&dir_output).expect("create dir");
    let dir_refused = validate_output_paths_preflight(&msg_path, &dir_output, &proc_path, true)
        .expect("preflight io");
    assert!(matches!(
        dir_refused,
        Err(TargetRefusal::OutputPathNotRegularFile { .. })
    ));

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        // Live symlink on --used-uuids-file is refused even with --overwrite.
        let target_file = dir.join("real_target.txt");
        fs::write(&target_file, "keep\n").expect("create target");
        let live_link = dir.join("live_used.txt");
        symlink(&target_file, &live_link).expect("create live symlink");
        let live_refused = validate_output_paths_preflight(&msg_path, &live_link, &proc_path, true)
            .expect("preflight io");
        assert!(matches!(
            live_refused,
            Err(TargetRefusal::OutputPathIsSymlink { .. })
        ));

        // Dangling symlink on --used-uuids-file is refused even with --overwrite.
        let dangling_link = dir.join("dangling_used.txt");
        symlink(
            Path::new("/nonexistent/dangling_target.txt"),
            &dangling_link,
        )
        .expect("create dangling symlink");
        let dangling_refused =
            validate_output_paths_preflight(&msg_path, &dangling_link, &proc_path, true)
                .expect("preflight io");
        assert!(matches!(
            dangling_refused,
            Err(TargetRefusal::OutputPathIsSymlink { .. })
        ));

        // Dangling symlink on processed checkpoint is also refused.
        let dangling_proc = dir.join("dangling.processed");
        symlink(Path::new("/nonexistent/proc_target.txt"), &dangling_proc)
            .expect("create dangling proc symlink");
        let proc_refused =
            validate_output_paths_preflight(&msg_path, &used_path, &dangling_proc, true)
                .expect("preflight io");
        assert!(matches!(
            proc_refused,
            Err(TargetRefusal::OutputPathIsSymlink { .. })
        ));
    }
}

#[tokio::test]
async fn fs_artifact_store_persists_resumes_and_resets_files() {
    let dir = TempDir::new("store");
    let msg_path = dir.join("message_ids.txt");
    let used_path = dir.join("used_sfs_uuids.txt");
    let proc_path = dir.join("message_ids.processed");

    let store = FsScanArtifactStore::new(msg_path.clone(), used_path.clone(), proc_path.clone());
    assert!(
        store
            .load_cached_message_ids()
            .await
            .expect("load")
            .is_none()
    );

    let m1 = Uuid::now_v7();
    let u1 = Uuid::now_v7();
    store.save_message_ids(&[m1]).await.expect("save ids");
    assert_eq!(
        store.load_cached_message_ids().await.expect("reload"),
        Some(vec![m1])
    );

    store.append_used_uuids(&[u1]).await.expect("append used");
    store
        .append_processed_message_ids(&[m1])
        .await
        .expect("append proc");

    assert!(
        store
            .load_existing_used_uuids()
            .await
            .expect("load used")
            .contains(&u1)
    );
    assert!(
        store
            .load_processed_message_ids()
            .await
            .expect("load proc")
            .contains(&m1)
    );

    store
        .reset_outputs_for_overwrite()
        .await
        .expect("reset outputs");
    assert!(
        store
            .load_existing_used_uuids()
            .await
            .expect("empty used")
            .is_empty()
    );
    assert!(
        store
            .load_processed_message_ids()
            .await
            .expect("empty proc")
            .is_empty()
    );
    assert!(!proc_path.exists());
    assert!(used_path.exists());
}
