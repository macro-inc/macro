use super::*;

fn workflow() -> serde_yaml::Value {
    let yaml = crate::workflows::render_gh_workflow(deploy_openbao)().expect("workflow yaml");
    serde_yaml::from_str(&yaml).expect("parse")
}

fn role_to_assume(job: &serde_yaml::Value) -> String {
    job["steps"]
        .as_sequence()
        .expect("steps")
        .iter()
        .find_map(|step| step["with"]["role-to-assume"].as_str())
        .expect("an OIDC credentials step")
        .to_owned()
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
fn preview_assumes_the_read_only_roles() {
    let root = workflow();
    let preview = &root["jobs"]["preview"];
    assert!(preview["environment"].is_null());
    assert_eq!(
        role_to_assume(preview),
        "arn:aws:iam::569036502058:role/openbao-ci/openbao-preview-main"
    );
    let script = preview["steps"]
        .as_sequence()
        .expect("steps")
        .iter()
        .find(|step| step["name"].as_str() == Some("Preview"))
        .expect("preview step");
    assert!(
        script["run"]
            .as_str()
            .is_some_and(|run| run.contains("openbao:deployRoleArn=$OPENBAO_PREVIEW_ROLE_ARN")),
        "the OpenBao-account side of a preview uses the read-only role"
    );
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
        role_to_assume(up),
        "arn:aws:iam::569036502058:role/openbao-ci/openbao-deploy-main-${{ inputs.env }}"
    );
    assert_eq!(
        up["steps"][0]["name"].as_str(),
        Some("Refuse branches other than main")
    );
}
