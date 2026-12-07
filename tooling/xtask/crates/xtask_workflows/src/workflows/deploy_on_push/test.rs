use anyhow::Result;

use super::*;

#[test]
fn web_publication_waits_for_sync_protocol_support() -> Result<()> {
    let dev = crate::workflows::render_gh_workflow(deploy_on_push)()?;
    let prod = crate::workflows::render_gh_workflow(
        crate::workflows::release_production::release_production,
    )()?;

    for (environment, yaml, web_job, build_job) in [
        ("dev", dev, "deploy-web-app", "build-web-app"),
        ("prod", prod, "deploy", "build"),
    ] {
        let workflow: serde_yaml::Value = serde_yaml::from_str(&yaml)?;
        let jobs = &workflow["jobs"];
        let needs = jobs[web_job]["needs"].as_sequence().expect("dependencies");
        assert!(
            needs.contains(&serde_yaml::Value::from("deploy-sync-service")),
            "{environment} must deploy sync-service before publishing the web app"
        );
        assert!(needs.contains(&serde_yaml::Value::from(build_job)));
        assert!(
            jobs[web_job]["if"].is_null(),
            "failed sync deployment must prevent web publication"
        );
        assert!(
            jobs[build_job]["needs"].is_null(),
            "the web build should still run in parallel with deployment"
        );
    }
    Ok(())
}
