use crate::core::LocalTokenProvider;

use super::LocalE2eTokenAdapter;

#[test]
fn load_fails_when_seed_directory_is_missing() {
    let temp_dir = tempfile::tempdir().unwrap();
    let adapter = LocalE2eTokenAdapter::from_repo_root(temp_dir.path().to_path_buf());

    let error = match adapter.load() {
        Ok(_) => panic!("expected missing seed directory to fail"),
        Err(error) => error,
    };

    assert!(
        error
            .to_string()
            .contains("failed to load local E2E seed fixtures")
    );
}
