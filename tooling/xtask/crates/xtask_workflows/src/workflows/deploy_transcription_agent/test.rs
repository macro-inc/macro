use super::*;

fn rendered(build: fn() -> Workflow) -> serde_yaml::Value {
    serde_yaml::from_str(&crate::workflows::render_gh_workflow(build)().expect("workflow yaml"))
        .expect("parse workflow")
}

const WORKFLOW: &str = "./.github/workflows/deploy_transcription_agent.yml";

/// Dev deploys when a push to main changes the agent; nothing else starts a
/// dev deploy by itself.
#[test]
fn a_push_to_main_that_changes_the_agent_deploys_dev() {
    let workflow = rendered(deploy_transcription_agent);
    let push = &workflow["on"]["push"];
    assert_eq!(
        push["branches"],
        serde_yaml::from_str::<serde_yaml::Value>("[main]").expect("yaml")
    );
    let paths: Vec<&str> = push["paths"]
        .as_sequence()
        .expect("paths")
        .iter()
        .filter_map(serde_yaml::Value::as_str)
        .collect();
    assert!(
        paths.contains(&"services/transcription_service/**"),
        "{paths:?}"
    );

    let deploy = &workflow["jobs"]["deploy"];
    let step = deploy["steps"]
        .as_sequence()
        .expect("steps")
        .iter()
        .find(|step| step["name"].as_str() == Some("Deploy with lk agent deploy"))
        .expect("deploy step");
    assert_eq!(
        step["env"]["DEPLOY_ENVIRONMENT"].as_str(),
        Some("${{ inputs.environment || 'dev' }}")
    );
}

/// The release deploys prod behind cloud storage, which the agent posts
/// transcripts to, with the AWS keys every other release deploy has.
#[test]
fn the_release_deploys_prod_behind_cloud_storage() {
    let release = rendered(crate::workflows::release_production::release_production);
    let job = &release["jobs"]["deploy-transcription-agent"];
    assert_eq!(job["uses"].as_str(), Some(WORKFLOW));
    assert_eq!(job["with"]["environment"].as_str(), Some("prod"));
    assert_eq!(
        job["needs"],
        serde_yaml::from_str::<serde_yaml::Value>("[deploy-cloud-storage]").expect("yaml")
    );
    for secret in ["AWS_ACCESS_KEY", "AWS_SECRET_ACCESS_KEY"] {
        assert_eq!(
            job["secrets"][secret].as_str(),
            Some(format!("${{{{ secrets.{secret} }}}}").as_str())
        );
    }
}

/// The CLI comes from one release, checked against its published digest.
#[test]
fn the_cli_is_pinned_and_verified() {
    let workflow = rendered(deploy_transcription_agent);
    let script = workflow["jobs"]["deploy"]["steps"]
        .as_sequence()
        .expect("steps")
        .iter()
        .find(|step| step["name"].as_str() == Some("Install the LiveKit CLI"))
        .and_then(|step| step["run"].as_str())
        .expect("install step");
    assert!(script.contains(&format!(
        "/v{LK_VERSION}/lk_{LK_VERSION}_linux_amd64.tar.gz"
    )));
    assert!(script.contains(&format!("{LK_SHA256}  $archive\" | sha256sum --check")));
}
