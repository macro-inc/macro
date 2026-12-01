/// Actions would expand this in the embedded source before the shell ever saw it.
#[test]
fn the_version_script_contains_no_actions_expressions() {
    assert!(!include_str!("../scripts/teammate_runtime_version.ts").contains("${{"));
}

#[test]
fn a_runtime_change_needs_a_greater_teammate_version() {
    let output = std::process::Command::new("node")
        .args(["--test", "teammate_runtime_version.test.ts"])
        .current_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/workflows/scripts"
        ))
        .env_remove("BASH_ENV")
        .output()
        .expect("run the version script's tests with Node");

    assert!(
        output.status.success(),
        "version script tests failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
