//! `secret scan` — Gitleaks over the commits a pull request adds, generated
//! into `code_check_secrets.yml`. `PR CI` calls it on every run, with no path
//! filter, and `CI gate` waits for it.
//!
//! The commit hook (`tooling/pii/scan.py`) runs Gitleaks only where it is
//! installed; this job runs it for every PR. It scans each commit between the
//! base and the PR head (`HEAD^1..HEAD^2` of the merge commit `PR CI` checks
//! out), not only the final diff, so a secret added and removed again on the
//! branch still fails: it would stay in the history once merged. It uses the
//! repository's `.gitleaks.toml`, redacts what it finds, and fails on any
//! finding.

use gh_workflow::{Event, Job, Level, Permissions, Run, Step, Workflow, WorkflowCall};

use crate::workflows::{runners, steps};

#[cfg(test)]
mod test;

/// The Gitleaks release the job runs (the one the Nix dev shell has, so the
/// commit hook and CI agree), and the SHA-256 of its `linux_x64` archive from
/// the release's checksums file.
const GITLEAKS_VERSION: &str = "8.30.1";
const GITLEAKS_SHA256: &str = "551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb";

/// Build the workflow.
pub fn code_check_secrets() -> Workflow {
    Workflow::new("secret scan")
        // Read-only: the job checks out code and scans it.
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_call(WorkflowCall::default()))
        .add_job("gitleaks", gitleaks())
}

fn gitleaks() -> Job {
    Job::default()
        .timeout_minutes(10u32)
        .name("Gitleaks")
        .runs_on(runners::Runner::TinyNoCache.to_string())
        // Depth 2 holds the merge commit and both parents; the scan deepens
        // the history until the base and the head meet.
        .add_step(steps::checkout_action(false, false).fetch_depth(2).step())
        .add_step(install_gitleaks())
        .add_step(
            Step::new("Scan the PR's commits")
                .run(include_str!("scripts/gitleaks_pr.sh"))
                .shell("bash"),
        )
}

/// Put the pinned Gitleaks release on `PATH`, after checking its archive.
fn install_gitleaks() -> Step<Run> {
    Step::new("Install Gitleaks")
        .run(format!(
            indoc::indoc! {r#"
                set -euo pipefail
                archive="$RUNNER_TEMP/gitleaks.tar.gz"
                curl -fsSL --retry 6 --retry-all-errors --connect-timeout 20 --max-time 60 --retry-max-time 300 \
                  -o "$archive" \
                  "https://github.com/gitleaks/gitleaks/releases/download/v{version}/gitleaks_{version}_linux_x64.tar.gz"
                echo "{sha256}  $archive" | sha256sum --check --quiet
                mkdir -p "$RUNNER_TEMP/gitleaks"
                tar -xzf "$archive" -C "$RUNNER_TEMP/gitleaks" gitleaks
                echo "$RUNNER_TEMP/gitleaks" >> "$GITHUB_PATH"
            "#},
            version = GITLEAKS_VERSION,
            sha256 = GITLEAKS_SHA256,
        ))
        .shell("bash")
}
