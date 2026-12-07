//! The roll-out script against stand-ins: Doppler (`curl`) answers each
//! config's operator key, `aws` presigns, and `teammates_admin` logs how it
//! was called and with which key.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const SOURCE_SHA: &str = "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6";

fn stub(directory: &Path, name: &str, script: &str) {
    let path = directory.join(name);
    std::fs::write(
        &path,
        format!("#!/usr/bin/env bash\nset -euo pipefail\n{script}\n"),
    )
    .expect("write stub");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("executable");
}

/// Runs the roll-out step for `environment` and returns how `teammates_admin` was called.
fn roll_out(environment: &str) -> String {
    let temp = tempfile::tempdir().expect("fixture directory");
    let directory = temp.path();
    stub(
        directory,
        "curl",
        r#"url=${@: -1}; config=${url#*config=}; config=${config%%&*}
printf '{"TEAMMATES_OPERATOR_KEY":"%s-key"}' "$config""#,
    );
    stub(
        directory,
        "aws",
        "echo https://example.invalid/runtime.tar.zst",
    );
    stub(
        directory,
        "teammates_admin",
        r#"printf '%s|key=%s\n' "$*" "$TEAMMATES_OPERATOR_KEY" >> "$CLI_DIR/calls""#,
    );
    let digest = "a".repeat(64);
    std::fs::write(
        directory.join("manifest.json"),
        format!(r#"{{"version":"{SOURCE_SHA}","digest":"{digest}"}}"#),
    )
    .expect("write manifest");
    let checksum = std::process::Command::new("sha256sum")
        .arg(directory.join("teammates_admin"))
        .output()
        .expect("sha256sum");
    let checksum = String::from_utf8_lossy(&checksum.stdout)
        .split_whitespace()
        .next()
        .expect("a checksum")
        .to_string();

    let output = std::process::Command::new("bash")
        .args([
            "-c",
            "export PATH=\"$STUB_BIN:$PATH\"\nexec bash \"$STUB_SCRIPT\"",
        ])
        // CI's dev shell sets `BASH_ENV`, which would put the real `curl`
        // back in front of the stand-in.
        .env_remove("BASH_ENV")
        .env("STUB_BIN", directory)
        .env(
            "STUB_SCRIPT",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/workflows/scripts/agent_runtime_rollout_run.sh"),
        )
        .env("ENVIRONMENT", environment)
        .env("GITHUB_REF", "refs/heads/main")
        .env("CLI_DIR", directory)
        .env("CLI_SHA256", checksum)
        .env("ARTIFACT_DIR", directory)
        .env("RUNNER_TEMP", directory)
        .env("NIX_CACHE_URL", "s3://fixture-bucket?region=us-east-1")
        .env("SOURCE_SHA", SOURCE_SHA)
        .env("COMPUTER", "00000000-0000-0000-0000-000000000001")
        .env("DOPPLER_TOKEN", "doppler-token")
        .env("GITHUB_STEP_SUMMARY", "/dev/null")
        .output()
        .expect("run the roll-out script");
    assert!(output.status.success(), "{output:?}");
    std::fs::read_to_string(directory.join("calls")).expect("teammates_admin ran")
}

#[test]
fn a_rollout_acts_on_the_environment_it_was_dispatched_for_with_that_environments_key() {
    for (environment, key) in [("dev", "dev-key"), ("prod", "prd-key")] {
        let calls = roll_out(environment);
        assert!(
            calls.starts_with(&format!("--env {environment} runtime update ")),
            "{calls}"
        );
        assert!(
            calls.trim_end().ends_with(&format!("|key={key}")),
            "{calls}"
        );
    }
}
