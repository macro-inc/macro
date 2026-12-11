use super::*;

fn workflow() -> serde_yaml::Value {
    let yaml = crate::workflows::render_gh_workflow(deploy_monitoring)().expect("workflow yaml");
    serde_yaml::from_str(&yaml).expect("parse")
}

fn paths(event: &serde_yaml::Value) -> Vec<&str> {
    event["paths"]
        .as_sequence()
        .expect("paths")
        .iter()
        .filter_map(serde_yaml::Value::as_str)
        .collect()
}

#[test]
fn triggers_on_monitoring_stack_changes_excluding_markdown() {
    let root = workflow();
    for event in ["pull_request", "push"] {
        assert_eq!(
            root["on"][event]["branches"][0].as_str(),
            Some("main"),
            "{event}"
        );
        assert_eq!(
            paths(&root["on"][event]),
            vec![STACK_GLOB, MARKDOWN_IGNORE_GLOB],
            "{event}"
        );
    }
    assert!(root["on"]["workflow_dispatch"]["inputs"]["action"].is_mapping());
}

#[test]
fn deploy_serializes_without_cancellation_and_guards_main() {
    let root = workflow();
    let deploy = &root["jobs"]["deploy"];
    assert_eq!(
        deploy["concurrency"]["group"].as_str(),
        Some("deploy-monitoring-prod")
    );
    assert_eq!(
        deploy["concurrency"]["cancel-in-progress"].as_bool(),
        Some(false)
    );
    assert_eq!(
        deploy["steps"][0]["name"].as_str(),
        Some("Refuse branches other than main")
    );
    let run = deploy["steps"]
        .as_sequence()
        .expect("steps")
        .last()
        .expect("deploy step")["run"]
        .as_str()
        .expect("run");
    assert!(run.contains("pulumi up --yes --stack macro-inc/prod"));
}

#[test]
fn secrets_stay_scoped_to_pulumi_steps_and_no_aws_keys_are_passed() {
    let root = workflow();
    assert_eq!(root["permissions"]["contents"].as_str(), Some("read"));
    assert!(root["permissions"]["pull-requests"].is_null());

    let text = serde_yaml::to_string(&root).expect("yaml");
    assert!(
        !text.contains("AWS_ACCESS_KEY"),
        "monitoring manages Datadog only and needs no AWS keys"
    );

    for job in ["preview", "deploy"] {
        assert!(
            root["jobs"][job]["env"]["PULUMI_ACCESS_TOKEN"].is_null(),
            "secrets belong only on the Pulumi step, not on `{job}`"
        );
        let steps = root["jobs"][job]["steps"].as_sequence().expect("steps");
        let last = steps.last().expect("pulumi step");
        assert_eq!(
            last["env"]["DD_HOST"].as_str(),
            Some("https://api.us5.datadoghq.com/")
        );
        assert!(last["env"]["PULUMI_ACCESS_TOKEN"].is_string());
        assert!(last["env"]["DD_API_KEY"].is_string());
        assert!(last["env"]["DD_APP_KEY"].is_string());
    }
}

#[test]
fn preview_skips_fork_prs_and_comments_only_on_prs() {
    let root = workflow();
    let preview = &root["jobs"]["preview"];
    let cond = preview["if"].as_str().expect("if");
    assert!(
        cond.contains("github.event.pull_request.head.repo.full_name == github.repository"),
        "{cond}"
    );
    assert_eq!(
        preview["permissions"]["pull-requests"].as_str(),
        Some("write")
    );
    let last = preview["steps"]
        .as_sequence()
        .expect("steps")
        .last()
        .expect("preview step");
    assert_eq!(last["with"]["command"].as_str(), Some("preview"));
    assert_eq!(last["with"]["stack-name"].as_str(), Some("macro-inc/prod"));
    assert_eq!(
        last["with"]["work-dir"].as_str(),
        Some("infra/stacks/monitoring")
    );
    assert_eq!(
        last["with"]["comment-on-pr"].as_str(),
        Some("${{ github.event_name == 'pull_request' }}")
    );
}
