use super::*;
use crate::workflows::{WORKFLOWS, render_gh_workflow};

fn workflow() -> serde_yaml::Value {
    let yaml = render_gh_workflow(connect_nightly)().expect("the workflow renders");
    serde_yaml::from_str(&yaml).expect("the workflow parses")
}

/// Tooling reads the latest nightly run by this file name.
#[test]
fn it_is_generated_as_connect_nightly_yml() {
    assert!(
        WORKFLOWS
            .iter()
            .any(|file| file.file_name == "connect_nightly.yml" && file.slug == "connect_nightly")
    );
}

#[test]
fn it_runs_at_six_utc_and_by_hand_with_seed_and_iters() {
    let workflow = workflow();
    assert_eq!(
        workflow["on"]["schedule"][0]["cron"].as_str(),
        Some("0 6 * * *")
    );
    let inputs = &workflow["on"]["workflow_dispatch"]["inputs"];
    assert_eq!(inputs["seed"]["required"].as_bool(), Some(false));
    assert!(inputs["seed"].get("default").is_none());
    assert_eq!(inputs["iters"]["default"].as_str(), Some("20000"));
    assert!(workflow["on"].get("pull_request").is_none());
}

fn fuzz_script(seed: &str, iters: &str) -> std::process::Output {
    let dir = tempfile::tempdir().expect("a fixture directory");
    let tooling = dir.path().join("connect/tooling");
    std::fs::create_dir_all(&tooling).expect("the fixture's tooling dir");
    // A stand-in test.sh that prints what it was given and fails, as a red
    // fuzz run would.
    std::fs::write(
        tooling.join("test.sh"),
        "#!/usr/bin/env bash\necho \"ran $CONNECT_FUZZ_SEED $CONNECT_FUZZ_ITERS\"\nexit 1\n",
    )
    .expect("write test.sh");
    std::process::Command::new("chmod")
        .args(["+x", "connect/tooling/test.sh"])
        .current_dir(dir.path())
        .status()
        .expect("chmod");
    std::process::Command::new("bash")
        .args(["-c", include_str!("../scripts/connect_nightly_fuzz.sh")])
        .current_dir(dir.path())
        .env_remove("BASH_ENV")
        .env("SEED_INPUT", seed)
        .env("ITERS_INPUT", iters)
        .env("RUN_ID", "4242")
        .output()
        .expect("run the fuzz script")
}

/// No seed is this run's ID; a failure prints the line that replays it.
#[test]
fn the_fuzz_script_defaults_the_seed_and_prints_the_replay() {
    let output = fuzz_script("", "");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout.contains("ran 4242 20000"), "{stdout}");
    assert!(
        stdout.contains("CONNECT_FUZZ_SEED=4242 CONNECT_FUZZ_ITERS=20000 just connect-test"),
        "{stdout}"
    );
}

#[test]
fn the_fuzz_script_refuses_what_is_not_a_number() {
    let output = fuzz_script("7; true", "100");
    assert_eq!(output.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("ran "));
    assert_eq!(fuzz_script("7", "100").status.code(), Some(1));
}

/// Actions would paste an expression into the script as code.
#[test]
fn the_script_contains_no_actions_expressions() {
    assert!(!include_str!("../scripts/connect_nightly_fuzz.sh").contains("${{"));
}
