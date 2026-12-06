use super::*;

fn workflow() -> serde_yaml::Value {
    let yaml = connect_tests()
        .expect("the workflow builds")
        .to_string()
        .expect("the workflow renders");
    serde_yaml::from_str(&yaml).expect("the workflow parses")
}

fn strings(value: &serde_yaml::Value) -> Vec<&str> {
    value
        .as_sequence()
        .expect("a list")
        .iter()
        .map(|item| item.as_str().expect("a string"))
        .collect()
}

/// A change to any directory the three binaries build from runs the stack;
/// workspace-hack, changed by every dependency bump anywhere, does not.
#[test]
fn push_paths_cover_every_closure_dir_but_workspace_hack() {
    let workflow = workflow();
    let paths = strings(&workflow["on"]["push"]["paths"]);
    let text = std::fs::read_to_string(xtask_paths::repo_root().join(CLOSURES.as_str()))
        .expect("read the closures");
    let json: serde_json::Value = serde_json::from_str(&text).expect("parse the closures");
    for package in STACK_PACKAGES {
        for dir in json["closures"][package].as_array().expect("a closure") {
            let dir = dir.as_str().expect("a directory");
            let glob = format!("{dir}/**");
            if dir == WORKSPACE_HACK {
                assert!(
                    !paths.contains(&glob.as_str()),
                    "{glob} is in the push paths"
                );
            } else {
                assert!(
                    paths.contains(&glob.as_str()),
                    "{glob} is missing: {paths:?}"
                );
            }
        }
    }
    for path in ["services/connect_service/**", "connect/tooling/**"] {
        assert!(paths.contains(&path), "{path} is missing");
    }
}

/// Pushes to `main` and runs by hand only: it builds and runs the whole stack,
/// too much for every pull request.
#[test]
fn it_runs_on_main_and_by_hand_never_on_pull_requests() {
    let workflow = workflow();
    assert_eq!(strings(&workflow["on"]["push"]["branches"]), ["main"]);
    assert!(workflow["on"].get("workflow_dispatch").is_some());
    assert!(workflow["on"].get("pull_request").is_none());
    assert!(workflow["on"].get("pull_request_target").is_none());
}

/// The scripts read what they need from their environment; Actions would
/// paste an expression into the script as code.
#[test]
fn the_scripts_contain_no_actions_expressions() {
    assert!(!include_str!("../scripts/connect_query_data.sh").contains("${{"));
}
