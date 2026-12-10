use super::*;

#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::sync::atomic::{AtomicU64, Ordering};

use macro_env::Environment;

use crate::core::generate_key_bundle;

static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let seq = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "generate_keys_outbound_test_{prefix}_{}_{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        self.0.as_path()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn writes_fresh_bundle_creates_missing_dir_and_sets_private_key_0600() {
    let root = TempDir::new("fresh");
    let nested = root.path().join("nested").join("output");
    let output_dir = OutputDir::parse(nested.as_os_str()).expect("valid output dir");
    let store = FsKeyOutputStore;

    let inspection = store.inspect(&output_dir).expect("inspect missing dir");
    assert!(inspection.existing_files.is_empty());
    assert!(inspection.symlink_targets.is_empty());

    let bundle = generate_key_bundle(Environment::Develop).expect("generate bundle");
    let written = store
        .write_bundle(&output_dir, &bundle, false)
        .expect("write fresh bundle");

    assert_eq!(written.private_key, nested.join("private.pem"));
    assert_eq!(written.public_key, nested.join("public.pem"));
    assert_eq!(written.jwks, nested.join("jwks.json"));

    assert_eq!(
        fs::read_to_string(&written.private_key).expect("read private.pem"),
        bundle.private_pem.as_str()
    );
    assert_eq!(
        fs::read_to_string(&written.public_key).expect("read public.pem"),
        bundle.public_pem
    );
    assert_eq!(
        fs::read_to_string(&written.jwks).expect("read jwks.json"),
        bundle.jwks_json
    );

    #[cfg(unix)]
    {
        let mode = fs::metadata(&written.private_key)
            .expect("private.pem metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "private.pem must be 0600, got {mode:o}");
    }
}

#[test]
fn refuses_existing_files_without_overwrite_and_replaces_with_0600_when_overwrite_enabled() {
    let root = TempDir::new("overwrite");
    let output_dir = OutputDir::parse(root.path().as_os_str()).expect("valid output dir");
    let store = FsKeyOutputStore;

    let existing_private = root.path().join("private.pem");
    fs::write(&existing_private, "sentinel-private-content").expect("seed existing private.pem");

    #[cfg(unix)]
    fs::set_permissions(&existing_private, fs::Permissions::from_mode(0o644))
        .expect("set loose initial mode");

    let inspection = store.inspect(&output_dir).expect("inspect existing");
    assert_eq!(inspection.existing_files, vec![existing_private.clone()]);
    assert!(inspection.symlink_targets.is_empty());

    let bundle = generate_key_bundle(Environment::Develop).expect("generate bundle");
    let err = store
        .write_bundle(&output_dir, &bundle, false)
        .expect_err("must refuse without overwrite");
    assert!(matches!(err, StoreError::ExistingFiles(_)));
    assert_eq!(
        fs::read_to_string(&existing_private).expect("read sentinel"),
        "sentinel-private-content"
    );
    assert!(!root.path().join("public.pem").exists());
    assert!(!root.path().join("jwks.json").exists());

    // Overwrite replaces files atomically and guarantees 0600 on private.pem.
    store
        .write_bundle(&output_dir, &bundle, true)
        .expect("write with overwrite");
    assert_eq!(
        fs::read_to_string(&existing_private).expect("read replaced private.pem"),
        bundle.private_pem.as_str()
    );

    #[cfg(unix)]
    {
        let mode = fs::metadata(&existing_private)
            .expect("replaced private.pem metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            mode, 0o600,
            "replaced private.pem must be 0600, got {mode:o}"
        );
    }
}

#[cfg(unix)]
#[test]
fn refuses_live_and_dangling_symlinks_even_with_overwrite() {
    let root = TempDir::new("symlink");
    let outside_target = root.path().join("outside.txt");
    fs::write(&outside_target, "do-not-overwrite").expect("seed outside target");

    let output_path = root.path().join("out");
    fs::create_dir_all(&output_path).expect("create out dir");
    symlink(&outside_target, output_path.join("private.pem")).expect("create live symlink");
    symlink(
        root.path().join("missing-target"),
        output_path.join("jwks.json"),
    )
    .expect("create dangling symlink");

    let output_dir = OutputDir::parse(output_path.as_os_str()).expect("valid output dir");
    let store = FsKeyOutputStore;

    let inspection = store.inspect(&output_dir).expect("inspect symlinks");
    assert_eq!(inspection.symlink_targets.len(), 2);

    let bundle = generate_key_bundle(Environment::Develop).expect("generate bundle");
    let err = store
        .write_bundle(&output_dir, &bundle, true)
        .expect_err("must refuse symlinks even with overwrite");
    assert!(matches!(err, StoreError::SymlinkTargets(_)));
    assert_eq!(
        fs::read_to_string(&outside_target).expect("outside target intact"),
        "do-not-overwrite"
    );
    assert!(!output_path.join("public.pem").exists());
}

#[test]
fn error_messages_never_leak_private_key_bytes() {
    let root = TempDir::new("no_leak");
    let file_as_dir = root.path().join("not-a-dir");
    fs::write(&file_as_dir, "plain file").expect("write blocking file");

    let output_dir = OutputDir::parse(file_as_dir.as_os_str()).expect("valid path");
    let bundle = generate_key_bundle(Environment::Develop).expect("generate bundle");
    let err = FsKeyOutputStore
        .write_bundle(&output_dir, &bundle, true)
        .expect_err("non-directory output path must fail");

    let rendered = err.to_string();
    assert!(!rendered.contains("BEGIN RSA PRIVATE KEY"), "{rendered}");
    assert!(
        !rendered.contains(bundle.private_pem.as_str()),
        "{rendered}"
    );
}
