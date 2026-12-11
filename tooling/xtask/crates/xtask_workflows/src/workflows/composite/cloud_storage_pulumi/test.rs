use gh_workflow::CompositeAction;

use super::super::deploy_cloud_storage_pulumi::deploy_cloud_storage_pulumi;
use super::super::preview_cloud_storage_pulumi::preview_cloud_storage_pulumi;

/// The env of every step in `action` that runs Pulumi: a `pulumi/actions`
/// step with a command (one without only installs the CLI) or a script
/// calling `pulumi up`.
fn pulumi_step_envs(action: CompositeAction) -> Vec<serde_yaml::Value> {
    let yaml = action.to_string().expect("action yaml");
    let root: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("parse");
    root["runs"]["steps"]
        .as_sequence()
        .expect("steps")
        .iter()
        .filter(|step| {
            step["uses"]
                .as_str()
                .is_some_and(|uses| uses.starts_with("pulumi/actions@"))
                && !step["with"]["command"].is_null()
                || step["run"]
                    .as_str()
                    .is_some_and(|run| run.contains("pulumi up"))
        })
        .map(|step| step["env"].clone())
        .collect()
}

#[test]
fn pulumi_downloads_provider_plugins_with_the_workflow_token() {
    for (name, action) in [
        ("deploy", deploy_cloud_storage_pulumi()),
        ("preview", preview_cloud_storage_pulumi()),
    ] {
        let envs = pulumi_step_envs(action);
        assert!(!envs.is_empty(), "{name} runs pulumi");
        for env in envs {
            assert_eq!(
                env["GITHUB_TOKEN"].as_str(),
                Some("${{ github.token }}"),
                "{name}'s pulumi step downloads plugins from GitHub releases unauthenticated"
            );
        }
    }
}
