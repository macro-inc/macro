use super::*;

fn rendered_yaml() -> String {
    build_agent_daemon_on_tag()
        .to_string()
        .expect("daemon workflow should serialize")
}

#[test]
fn linux_jobs_enter_the_agent_daemon_shell() {
    let yaml = rendered_yaml();
    assert_eq!(
        yaml.matches("shell: agent-daemon").count(),
        LINUX_TARGETS.len(),
        "every Linux target should request the agent-daemon shell"
    );
}

#[test]
fn linux_jobs_wire_the_s3_nix_cache() {
    let yaml = rendered_yaml();
    assert_eq!(
        yaml.matches("nix-cache-url: ${{ vars.NIX_CACHE_URL }}")
            .count(),
        LINUX_TARGETS.len()
    );
}

#[test]
fn publish_runs_when_any_platform_succeeds() {
    let yaml = rendered_yaml();
    let publish = yaml
        .split("\n  publish-daemon:\n")
        .nth(1)
        .expect("publish-daemon job");
    let if_line = publish
        .lines()
        .find(|line| line.trim_start().starts_with("if:"))
        .expect("publish-daemon should tolerate individual platform failures");
    assert!(if_line.contains("!cancelled()"));
    assert!(if_line.contains("needs.resolve-ref.result"));
    assert!(if_line.contains(" || "));
    assert!(!if_line.contains(" && needs.build-daemon"));
    for target in all_targets() {
        assert!(if_line.contains(&format!("needs.{}.result == ''success''", job_id(target))));
    }
}

#[test]
fn every_release_carries_the_installers() {
    let yaml = rendered_yaml();
    let publish = yaml
        .split("\n  publish-daemon:\n")
        .nth(1)
        .expect("publish-daemon job");
    assert!(
        publish.contains(INSTALLERS_JOB),
        "publish waits for the installers"
    );
    assert!(yaml.contains("artifacts/macrod-install.sh"));
    assert!(yaml.contains("artifacts/macrod-install.ps1"));
}

#[test]
fn the_s3_job_can_publish_a_partial_tag_build() {
    let yaml = build_agent_daemon_on_tag()
        .to_string()
        .expect("daemon workflow");
    let workflow = crate::workflows::releases_s3::test::assert_publish_job(
        &yaml,
        "publish-daemon-s3",
        "macrod",
        "releases-s3-macrod",
    );
    let job = &workflow["jobs"]["publish-daemon-s3"];
    let condition = job["if"].as_str().expect("daemon publish condition");
    assert!(condition.contains("!cancelled()"), "{condition}");
    assert!(
        condition.contains("needs.resolve-ref.outputs.ref == github.ref"),
        "{condition}"
    );
    for target in all_targets() {
        let build = job_id(target);
        assert!(
            condition.contains(&format!("needs.{build}.result == 'success'")),
            "{condition}"
        );
    }
    let steps = job["steps"].as_sequence().expect("daemon publish steps");
    assert!(steps.iter().any(|step| {
        step["with"]["name"].as_str() == Some("macrod-installers")
            && step["if"]
                .as_str()
                .unwrap_or_default()
                .contains("needs.daemon-installers.result == 'success'")
    }));
}
