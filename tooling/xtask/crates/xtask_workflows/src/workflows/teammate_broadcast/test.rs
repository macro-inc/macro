use serde_yaml::Value;

/// Actions would expand this in the embedded source before the shell ever saw it.
#[test]
fn the_broadcast_script_contains_no_actions_expressions() {
    assert!(!include_str!("../scripts/teammate_broadcast.ts").contains("${{"));
}

#[test]
fn broadcast_files_are_validated_and_sent_by_the_rules() {
    let output = std::process::Command::new("node")
        .args(["--test", "teammate_broadcast.test.ts"])
        .current_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/workflows/scripts"
        ))
        .env_remove("BASH_ENV")
        .output()
        .expect("run the broadcast script's tests with Node");

    assert!(
        output.status.success(),
        "broadcast script tests failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Each send holds its environment's key; prod waits for dev; nothing runs on
/// Namespace, so a broadcast goes out when it has no runners.
#[test]
fn prod_sends_after_dev_from_github_hosted_runners() {
    let yaml = super::teammate_broadcast().to_string().expect("renders");
    let workflow: Value = serde_yaml::from_str(&yaml).expect("parses");
    let jobs = &workflow["jobs"];

    for job in ["plan", "send-dev", "send-prod"] {
        assert_eq!(jobs[job]["runs-on"], "ubuntu-latest", "{job}");
    }
    assert_eq!(
        jobs["send-dev"]["environment"]["name"],
        "teammate-broadcast-dev"
    );
    assert_eq!(
        jobs["send-prod"]["environment"]["name"],
        "teammate-broadcast-prod"
    );
    assert_eq!(
        jobs["send-prod"]["needs"],
        serde_yaml::from_str::<Value>("[plan, send-dev]").expect("parses")
    );
    assert!(
        jobs["plan"]["steps"]
            .as_sequence()
            .expect("steps")
            .iter()
            .all(|step| {
                !serde_yaml::to_string(step)
                    .expect("step renders")
                    .contains("secrets.")
            })
    );
}

/// The URLs are copies of `AgentHarnessServiceUrl`'s, which xtask_workflows
/// can't depend on cheaply; read them from its source instead.
#[test]
fn urls_match_the_agent_harness_service_url() {
    let source = include_str!("../../../../../../../crates/macro_service_urls/src/lib.rs");
    let start = source
        .find("pub AgentHarnessServiceUrl {")
        .expect("AgentHarnessServiceUrl is declared");
    let block = &source[start..start + source[start..].find('}').expect("block ends")];
    let url = |environment: &str| {
        let line = block
            .lines()
            .find(|line| line.trim_start().starts_with(&format!("{environment}:")))
            .expect("the environment has a URL");
        line.split('"').nth(1).expect("a quoted URL").to_string()
    };

    assert_eq!(super::DEV_URL, url("dev"));
    assert_eq!(super::PROD_URL, url("prod"));
}
