use super::*;

/// The scan reads the repository's config over the PR's own commits, and the
/// job can only read.
#[test]
fn scans_the_pr_commits_read_only() {
    let workflow = serde_json::to_value(code_check_secrets()).unwrap();
    assert_eq!(
        workflow["permissions"],
        serde_json::json!({"contents": "read"})
    );
    let script = include_str!("../scripts/gitleaks_pr.sh");
    assert!(script.contains("base=$(git rev-parse HEAD^1)"), "{script}");
    assert!(script.contains("head=$(git rev-parse HEAD^2)"), "{script}");
    assert!(script.contains("--log-opts=\"$base..$head\""), "{script}");
    assert!(script.contains("--config .gitleaks.toml"), "{script}");
    assert!(script.contains("--redact"), "{script}");
}

/// The install refuses an archive whose checksum doesn't match the pin.
#[test]
fn install_checks_the_pinned_archive() {
    let install = serde_json::to_value(install_gitleaks()).unwrap();
    let run = install["run"].as_str().unwrap();
    assert!(
        run.contains(&format!(
            "v{GITLEAKS_VERSION}/gitleaks_{GITLEAKS_VERSION}_linux_x64.tar.gz"
        )),
        "{run}"
    );
    assert!(
        run.contains(&format!(
            "{GITLEAKS_SHA256}  $archive\" | sha256sum --check"
        )),
        "{run}"
    );
}
