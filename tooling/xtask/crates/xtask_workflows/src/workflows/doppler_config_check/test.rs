use super::*;

fn workflow() -> serde_yaml::Value {
    let yaml = doppler_config_check().to_string().expect("workflow yaml");
    serde_yaml::from_str(&yaml).expect("workflow parses")
}

/// Every trigger `xtask doppler-bins` checks must start a run, or a config
/// change could skip live validation.
#[test]
fn the_trigger_covers_the_bin_triggers() {
    let workflow = workflow();
    let push = &workflow["on"]["push"];
    assert_eq!(push["branches"][0], "main");
    let paths = serde_yaml::to_string(&push["paths"]).unwrap();
    for glob in [
        ".github/services-config.json",
        "**/src/config.rs",
        "**/src/doppler_config.rs",
        "**/Cargo.toml",
        "tooling/xtask/crates/xtask_doppler_bins/**",
    ] {
        assert!(paths.contains(glob), "missing {glob}: {paths}");
    }
    assert!(workflow["on"]["pull_request"].is_null());
    assert!(workflow["on"]["pull_request_target"].is_null());
}

/// The token reaches only `main`'s code, in a job that no pull request's cache
/// feeds: its own volume and sccache, and no Nix seed.
#[test]
fn only_main_gets_the_token_and_no_pr_cache() {
    let workflow = workflow();
    let job = &workflow["jobs"]["doppler-config"];
    assert_eq!(job["if"], "github.ref == 'refs/heads/main'");
    let runs_on = job["runs-on"].as_str().unwrap();
    assert!(
        runs_on.ends_with(&format!("cache-tag={CACHE_TAG}")),
        "{runs_on}"
    );
    let yaml = serde_yaml::to_string(job).unwrap();
    assert!(!yaml.contains("seed-cache"), "{yaml}");
    assert!(!yaml.contains("sccache-ci"), "{yaml}");
    assert!(
        yaml.contains("DOPPLER_TOKEN: ${{ secrets.DOPPLER_TOKEN }}"),
        "{yaml}"
    );
    assert!(
        yaml.contains("MAIN_TESTS_BASE: ${{ github.event.before }}"),
        "{yaml}"
    );
    assert!(yaml.contains("validate Doppler configs"), "{yaml}");
}
