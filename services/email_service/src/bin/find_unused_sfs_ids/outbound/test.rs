use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use macro_env::Environment;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

use crate::core::{TargetRefusal, UnusedArtifactStore as _, parse_postgres_url};

use super::*;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "find_unused_sfs_ids_outbound_{label}_{}",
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
        used_uuids_file: Some("used_sfs_uuids.txt".to_owned()),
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
        tracing::info!(target: "find_unused_sfs_ids::test", "cli diagnostic event");
        tracing::trace!(target: "sqlx::query", "postgres://user:secret@db.example.com/macrodb");
        tracing::trace!(target: "sqlx::postgres", "secret-token-should-not-appear");
    });

    let output = String::from_utf8(buffer.0.lock().expect("lock buffer").clone()).expect("utf-8");
    assert!(output.contains("cli diagnostic event"), "{output}");
    assert!(!output.contains("secret"), "{output}");
    assert!(!output.contains("sqlx"), "{output}");
}

#[test]
fn preflight_enforces_overwrite_and_refuses_symlinks_on_all_three_paths() {
    let dir = TempDir::new("preflight");
    let used_path = dir.join("used_sfs_uuids.txt");
    let mappings_path = dir.join("all_sfs_mappings.txt");
    let unused_path = dir.join("unused_sfs_uuids.txt");

    fs::write(&used_path, "").expect("create used file");

    // Missing output file succeeds without --overwrite.
    let state = validate_artifact_paths_preflight(&used_path, &mappings_path, &unused_path, false)
        .expect("preflight io");
    assert!(matches!(
        state,
        Ok(ArtifactPreflight {
            used_uuids_exists: true,
            cache_exists: false,
            replacing_existing_output: false,
        })
    ));

    // Existing regular output file refuses without --overwrite, allows with --overwrite.
    fs::write(&unused_path, "").expect("create unused file");
    let refused =
        validate_artifact_paths_preflight(&used_path, &mappings_path, &unused_path, false)
            .expect("preflight io");
    assert!(matches!(refused, Err(TargetRefusal::OutputFileExists)));

    let allowed = validate_artifact_paths_preflight(&used_path, &mappings_path, &unused_path, true)
        .expect("preflight io");
    assert!(matches!(
        allowed,
        Ok(ArtifactPreflight {
            used_uuids_exists: true,
            cache_exists: false,
            replacing_existing_output: true,
        })
    ));

    // Directory on any artifact path is refused even with --overwrite.
    let dir_path = dir.join("some_dir");
    fs::create_dir(&dir_path).expect("create dir");
    for (used, mappings, unused) in [
        (&dir_path, &mappings_path, &unused_path),
        (&used_path, &dir_path, &unused_path),
        (&used_path, &mappings_path, &dir_path),
    ] {
        let dir_refused =
            validate_artifact_paths_preflight(used, mappings, unused, true).expect("preflight io");
        assert!(matches!(
            dir_refused,
            Err(TargetRefusal::ArtifactPathNotRegularFile { .. })
        ));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let target_file = dir.join("real_target.txt");
        fs::write(&target_file, "keep\n").expect("create target");

        let live_link = dir.join("live_link.txt");
        symlink(&target_file, &live_link).expect("create live symlink");

        let dangling_link = dir.join("dangling_link.txt");
        symlink(
            Path::new("/nonexistent/dangling_target.txt"),
            &dangling_link,
        )
        .expect("create dangling symlink");

        // Live and dangling symlinks are refused on ALL 3 artifact paths even with --overwrite.
        for link in [&live_link, &dangling_link] {
            for (used, mappings, unused) in [
                (link, &mappings_path, &unused_path),
                (&used_path, link, &unused_path),
                (&used_path, &mappings_path, link),
            ] {
                let link_refused = validate_artifact_paths_preflight(used, mappings, unused, true)
                    .expect("preflight io");
                assert!(matches!(
                    link_refused,
                    Err(TargetRefusal::ArtifactPathIsSymlink { .. })
                ));
            }
        }
    }
}

#[tokio::test]
async fn fs_artifact_store_validates_uuids_and_writes_sorted_outputs() {
    let dir = TempDir::new("store");
    let used_path = dir.join("used_sfs_uuids.txt");
    let mappings_path = dir.join("all_sfs_mappings.txt");
    let unused_path = dir.join("unused_sfs_uuids.txt");

    let u1 = Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("u1");
    let u2 = Uuid::parse_str("22222222-2222-4222-8222-222222222222").expect("u2");
    fs::write(&used_path, format!("{u1}\n\n")).expect("write used");

    let store = FsUnusedArtifactStore::new(
        used_path.clone(),
        mappings_path.clone(),
        unused_path.clone(),
    );

    assert_eq!(store.load_used_uuids().await.expect("load used").len(), 1);
    assert!(
        store
            .load_cached_mapping_uuids()
            .await
            .expect("missing cache")
            .is_none()
    );

    store
        .save_mapping_uuids(&[u1, u2])
        .await
        .expect("save mappings");
    let cached = store
        .load_cached_mapping_uuids()
        .await
        .expect("reload mappings")
        .expect("cache exists");
    assert_eq!(cached.len(), 2);

    store
        .write_unused_uuids(&[u2], false)
        .await
        .expect("write unused");
    assert_eq!(
        fs::read_to_string(&unused_path).expect("read unused"),
        format!("{u2}\n")
    );

    // Without overwrite, writing again fails with create_new.
    assert!(store.write_unused_uuids(&[u1], false).await.is_err());

    // With overwrite, replaces content cleanly.
    store
        .write_unused_uuids(&[u1], true)
        .await
        .expect("overwrite unused");
    assert_eq!(
        fs::read_to_string(&unused_path).expect("read overwritten unused"),
        format!("{u1}\n")
    );

    // Malformed UUID line in used_uuids_file fails cleanly without echoing line text.
    fs::write(&used_path, format!("{u1}\nsensitive-malformed-token\n"))
        .expect("write malformed used");
    let err = store
        .load_used_uuids()
        .await
        .expect_err("malformed line must fail");
    assert!(err.to_string().contains("line 2"), "{err}");
    assert!(
        !err.to_string().contains("sensitive-malformed-token"),
        "{err}"
    );
}
