use super::*;

fn yaml() -> String {
    web_preview().to_string().expect("workflow yaml")
}

#[test]
fn build_job_uses_remote_sccache_and_wasm_cache() {
    let build = yaml();
    assert!(
        build.contains("namespace-profile-linux-mid"),
        "wasm compile needs the mid runner: {build}"
    );
    assert!(
        build.contains("nsc cache sccache setup --cache_name web-ci"),
        "build must use the shared web-ci remote sccache: {build}"
    );
    let configure = build
        .find("nsc cache sccache setup")
        .expect("remote cache configuration");
    let start = build
        .find("run: sccache --start-server")
        .expect("start the server in a separate step with the exported credentials");
    let build_command = build.find("just build-").expect("web build command");
    assert!(configure < start && start < build_command);
    assert!(
        build.contains(".wasm-pack"),
        "build must persist wasm-pack's wasm-opt cache: {build}"
    );
    assert!(
        build.contains("just build-dev"),
        "build still produces the vite bundle: {build}"
    );
    let package_cache = format!("WASM_PKG_CACHE_DIR: {}", vars::WASM_PKG_CACHE_DIR);
    assert!(build.contains(&package_cache), "{build}");
    assert!(build.contains("WASM_PKG_HTTP_CACHE: '1'"), "{build}");
}

/// The run exists to deploy, so a failed deploy fails it; a run whose commit
/// is no longer the PR's head deploys nothing.
#[test]
fn preview_steps_follow_the_build_and_fail_the_run() {
    let build = yaml();
    let build_at = build.find("just build-dev").expect("bundle");
    let deploy_at = build.find("scripts/preview/deploy.ts").expect("deploy");
    assert!(
        build_at < deploy_at,
        "the deploy reuses the bundle: {build}"
    );
    assert!(
        build.contains("--skip-build"),
        "the deploy must not rebuild: {build}"
    );
    for name in [
        "Configure AWS Credentials",
        "Get or create preview ID",
        "Validate bucket name",
        "Deploy to S3",
        "Comment on PR",
    ] {
        let step = build
            .split(&format!("name: {name}"))
            .nth(1)
            .and_then(|rest| rest.split("\n      - ").next())
            .unwrap_or_else(|| panic!("{name} step: {build}"));
        assert!(!step.contains("continue-on-error"), "{name}: {step}");
        assert!(
            step.contains("if: steps.head.outputs.current == 'true'"),
            "{name}: {step}"
        );
    }
}

/// PR jobs write the Nix seed, so the job holding AWS credentials doesn't
/// read it.
#[test]
fn the_build_holds_the_credentials_and_not_the_nix_seed() {
    let build = yaml();
    assert!(!build.contains("seed-cache"), "{build}");
    assert!(build.contains("aws-access-key-id"), "{build}");
}

/// Only a PR with the label builds; adding another label, or re-running an
/// older commit's run, neither builds in the PR's group nor cancels a build.
#[test]
fn builds_only_with_the_label() {
    let workflow: serde_yaml::Value = serde_yaml::from_str(&yaml()).unwrap();
    let types = &workflow["on"]["pull_request"]["types"];
    assert_eq!(
        types,
        &serde_yaml::from_str::<serde_yaml::Value>("[labeled, synchronize, reopened]").unwrap()
    );
    let wanted = format!(
        "contains(github.event.pull_request.labels.*.name, '{LABEL}') && !(github.event.action == 'labeled' && github.event.label.name != '{LABEL}') && github.event.pull_request.head.repo.full_name == github.repository"
    );
    assert_eq!(
        workflow["jobs"]["build"]["if"].as_str(),
        Some(wanted.as_str())
    );
    assert_eq!(
        workflow["concurrency"]["group"].as_str(),
        Some(
            format!(
                "web-preview-${{{{ github.event.pull_request.number }}}}-${{{{ {wanted} && github.run_attempt == '1' && 'build' || github.run_id }}}}"
            )
            .as_str()
        )
    );
}
