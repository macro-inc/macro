use super::*;

/// Actions would expand this in the embedded source before the shell ever saw it.
#[test]
fn the_sync_script_contains_no_actions_expressions() {
    assert!(!include_str!("../scripts/sync_public_releases.ts").contains("${{"));
}

#[test]
fn the_sync_copies_what_the_public_repository_lacks() {
    let output = std::process::Command::new("node")
        .args(["--test", "sync_public_releases.test.ts"])
        .current_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/workflows/scripts"
        ))
        .env_remove("BASH_ENV")
        .output()
        .expect("run the release sync's tests with Node");

    assert!(
        output.status.success(),
        "release sync tests failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// On the public repository the job would copy its releases onto themselves.
#[test]
fn the_sync_runs_only_where_releases_are_made() {
    let yaml = crate::workflows::render_gh_workflow(sync_public_releases)()
        .expect("render the release sync");
    assert!(
        yaml.contains(&format!("github.repository == '{SOURCE_REPOSITORY}'")),
        "{yaml}"
    );
    assert_ne!(SOURCE_REPOSITORY, TARGET_REPOSITORY);
}
