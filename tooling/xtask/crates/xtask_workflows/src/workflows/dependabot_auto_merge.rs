//! `Dependabot Auto-Merge` — enables squash auto-merge on safe Dependabot PRs
//! (patch and minor version updates, and patch/minor security updates; never
//! major bumps, updates with maintainer changes, `github-actions` updates whose
//! workflows are generated from `actions.lock`, or root `bun` updates that need
//! `nix-support/node_modules-hashes.json` refreshed). Generated into
//! `dependabot-auto-merge.yml`.
//!
//! Uses `pull_request_target` gated on `pull_request.user.login == 'dependabot[bot]'`
//! and same-repository head so `gh pr merge --auto --squash` runs with a write
//! token without relying on the spoofable `github.actor` context.
//! `dependabot/fetch-metadata` also verifies Dependabot's signed commits. Checks
//! out nothing and executes no PR code. Merge still requires the branch
//! ruleset's `CI gate` and `cla` checks to pass.

use gh_workflow::expr::typed::{StepHandle, StepOutput, Str, github};
use gh_workflow::{
    Event, Job, Level, Permissions, PullRequestTarget, PullRequestType, Run, Step, Use, Workflow,
};

use crate::workflows::actions::DependabotFetchMetadata;

struct MetadataOutputs {
    update_type: StepOutput<Str>,
    maintainer_changes: StepOutput<Str>,
    package_ecosystem: StepOutput<Str>,
    directory: StepOutput<Str>,
}

const METADATA: StepHandle<MetadataOutputs> = StepHandle::new(
    "metadata",
    MetadataOutputs {
        update_type: DependabotFetchMetadata::update_type_output("metadata"),
        maintainer_changes: DependabotFetchMetadata::maintainer_changes_output("metadata"),
        package_ecosystem: DependabotFetchMetadata::package_ecosystem_output("metadata"),
        directory: DependabotFetchMetadata::directory_output("metadata"),
    },
);

/// Build the workflow.
pub fn dependabot_auto_merge() -> Workflow {
    Workflow::new("Dependabot Auto-Merge")
        .on(Event::default().pull_request_target(
            PullRequestTarget::default()
                .add_branch("main")
                .add_type(PullRequestType::Opened)
                .add_type(PullRequestType::Synchronize)
                .add_type(PullRequestType::Reopened),
        ))
        .add_job("auto-merge", auto_merge_job())
}

fn auto_merge_job() -> Job {
    Job::default()
        .name("Enable auto-merge for safe Dependabot updates")
        .cond(
            github()
                .event::<Str>("pull_request.user.login")
                .eq("dependabot[bot]")
                .and(
                    github()
                        .event::<Str>("pull_request.head.repo.full_name")
                        .eq(github().repository()),
                ),
        )
        .runs_on("ubuntu-latest")
        .timeout_minutes(5u32)
        .permissions(Permissions {
            contents: Some(Level::Write),
            pull_requests: Some(Level::Write),
            ..Default::default()
        })
        .add_step(fetch_metadata())
        .add_step(enable_auto_merge())
}

fn fetch_metadata() -> Step<Use> {
    DependabotFetchMetadata::new("Fetch Dependabot metadata")
        .step()
        .id(METADATA.id())
}

fn enable_auto_merge() -> Step<Run> {
    // `dependabot/fetch-metadata` extracts `package-ecosystem` from the branch
    // prefix (`dependabot/github_actions/...`), so reject both `github_actions`
    // and `github-actions`. Also skip root `bun` (`/`), which requires
    // refreshing `nix-support/node_modules-hashes.json` before running CI.
    let not_github_actions = METADATA
        .outputs
        .package_ecosystem
        .read()
        .ne("github_actions")
        .and(
            METADATA
                .outputs
                .package_ecosystem
                .read()
                .ne("github-actions"),
        );

    let not_root_bun = !(METADATA
        .outputs
        .package_ecosystem
        .read()
        .eq("bun")
        .and(METADATA.outputs.directory.read().eq("/")));

    let safe_update = METADATA
        .outputs
        .update_type
        .read()
        .eq("version-update:semver-patch")
        .or(METADATA
            .outputs
            .update_type
            .read()
            .eq("version-update:semver-minor"))
        .and(METADATA.outputs.maintainer_changes.read().ne("true"))
        .and(not_github_actions)
        .and(not_root_bun);

    Step::new("Enable squash auto-merge")
        .run(indoc::indoc! {r#"
            set -euo pipefail
            if [ -n "$(gh pr view "$PR_URL" --json autoMergeRequest --jq '.autoMergeRequest // empty')" ]; then
              echo "Auto-merge is already enabled for $PR_URL"
              exit 0
            fi
            gh pr merge --auto --squash "$PR_URL"
        "#})
        .shell("bash")
        .if_condition(safe_update)
        .add_env(("PR_URL", github().event::<Str>("pull_request.html_url")))
        .add_env(("GH_TOKEN", github().token()))
}
