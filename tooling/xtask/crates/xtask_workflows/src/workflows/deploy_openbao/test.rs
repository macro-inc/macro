use super::*;

fn workflow() -> serde_yaml::Value {
    let yaml = crate::workflows::render_gh_workflow(deploy_openbao)().expect("workflow yaml");
    serde_yaml::from_str(&yaml).expect("parse")
}

fn roles_to_assume(job: &serde_yaml::Value) -> Vec<String> {
    job["steps"]
        .as_sequence()
        .expect("steps")
        .iter()
        .filter_map(|step| step["with"]["role-to-assume"].as_str())
        .map(str::to_owned)
        .collect()
}

fn step<'a>(job: &'a serde_yaml::Value, name: &str) -> &'a serde_yaml::Value {
    job["steps"]
        .as_sequence()
        .expect("steps")
        .iter()
        .find(|step| step["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("no step `{name}`"))
}

#[test]
fn offers_only_stacks_that_exist() {
    let root = workflow();
    let env = &root["on"]["workflow_dispatch"]["inputs"]["env"];
    let options = env["options"]
        .as_sequence()
        .expect("options")
        .iter()
        .filter_map(serde_yaml::Value::as_str)
        .collect::<Vec<_>>();
    assert_eq!(options, vec!["dev", "prod"]);
    let stack_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../..")
        .join(STACK_DIR);
    for option in options {
        let config = stack_dir.join(format!("Pulumi.{option}.yaml"));
        assert!(config.is_file(), "no {}", config.display());
    }
}

#[test]
fn started_by_hand_with_oidc_and_no_aws_key() {
    let root = workflow();
    let on = root["on"].as_mapping().expect("on");
    assert_eq!(
        on.keys()
            .filter_map(serde_yaml::Value::as_str)
            .collect::<Vec<_>>(),
        vec!["workflow_dispatch"]
    );
    assert!(root["permissions"]["id-token"].is_null());
    assert_eq!(root["permissions"]["contents"].as_str(), Some("read"));
    for job in ["preview", "up"] {
        assert_eq!(
            root["jobs"][job]["permissions"]["id-token"].as_str(),
            Some("write")
        );
    }
    let text = serde_yaml::to_string(&root).expect("yaml");
    assert!(
        !text.contains("AWS_ACCESS_KEY"),
        "OpenBao deploys use OIDC roles, never the long-lived key"
    );
    for job in ["preview", "up"] {
        assert!(
            root["jobs"][job]["env"]["PULUMI_ACCESS_TOKEN"].is_null(),
            "only the Pulumi step sees the state token"
        );
    }
}

#[test]
fn preview_assumes_the_read_only_role_in_each_account_and_keeps_the_stack_config() {
    let root = workflow();
    let preview = &root["jobs"]["preview"];
    assert!(preview["environment"].is_null());
    assert_eq!(
        roles_to_assume(preview),
        vec![
            "arn:aws:iam::169344408001:role/openbao-deploy/openbao-preview",
            "arn:aws:iam::569036502058:role/openbao-ci/openbao-preview-main",
        ]
    );
    let run = step(preview, "Preview")["run"].as_str().expect("run");
    assert!(
        !run.contains("--config"),
        "a preview shows the plan `up` applies, with the same config"
    );
}

#[test]
fn sessions_reach_pulumi_only_as_profiles_and_are_removed() {
    let root = workflow();
    for job in ["preview", "up"] {
        let job = &root["jobs"][job];
        for (name, profile) in [
            ("Assume the OpenBao-account role", "openbao"),
            ("Assume the main-account role", "main"),
        ] {
            let with = &step(job, name)["with"];
            assert_eq!(with["aws-profile"].as_str(), Some(profile));
            assert_eq!(with["output-env-credentials"].as_str(), Some("false"));
        }
        let text = serde_yaml::to_string(job).expect("yaml");
        assert!(!text.contains("AWS_ACCESS_KEY_ID") && !text.contains("AWS_SECRET_ACCESS_KEY"));
        let pulumi = job["steps"]
            .as_sequence()
            .expect("steps")
            .iter()
            .find(|step| step["env"]["PULUMI_ACCESS_TOKEN"].is_string())
            .expect("the Pulumi step");
        assert_eq!(pulumi["env"]["AWS_PROFILE"].as_str(), Some("main"));
        let cleanup = step(job, "Remove the credentials");
        assert_eq!(cleanup["if"].as_str(), Some("always()"));
        assert!(
            cleanup["run"]
                .as_str()
                .expect("run")
                .contains("~/.docker/config.json")
        );
        let names: Vec<&str> = job["steps"]
            .as_sequence()
            .expect("steps")
            .iter()
            .filter_map(|step| step["name"].as_str())
            .collect();
        assert_eq!(names.last(), Some(&"Remove the credentials"));
    }
}

#[test]
fn up_waits_for_the_preview_and_the_environment_and_never_cancels() {
    let root = workflow();
    let up = &root["jobs"]["up"];
    assert_eq!(up["needs"][0].as_str(), Some("preview"));
    assert_eq!(up["if"].as_str(), Some("inputs.action == 'up'"));
    assert_eq!(
        up["environment"]["name"].as_str(),
        Some("openbao-${{ inputs.env }}")
    );
    assert_eq!(
        up["concurrency"]["cancel-in-progress"].as_bool(),
        Some(false)
    );
    assert_eq!(
        roles_to_assume(up),
        vec![
            "arn:aws:iam::169344408001:role/openbao-deploy/openbao-deploy-${{ inputs.env }}",
            "arn:aws:iam::569036502058:role/openbao-ci/openbao-deploy-main-${{ inputs.env }}",
        ]
    );
    assert_eq!(
        up["steps"][0]["name"].as_str(),
        Some("Refuse branches other than main")
    );
}
