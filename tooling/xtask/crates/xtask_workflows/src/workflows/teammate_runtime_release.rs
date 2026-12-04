//! `Teammate runtime release` — publishes the agent teammate runtime that
//! `main` builds to the release catalog, numbering it itself.
//!
//! On a push to `main` that touches the runtime's inputs ([`PATHS`]), or a
//! dispatch from `main` to retry one (`scripts/teammate_runtime_release.sh`),
//! for a commit on `main` that descends from the newest release's: evaluate `.#macro-agent-runtime`'s derivation and
//! stop, without a build, when the newest release of its `major.minor` has
//! it. Otherwise build it and stop when that newest release has the same
//! archive. Otherwise publish the bundle under `agent-runtime-bundles/<sha>/`
//! (the same bundle the Agent runtime rollout publishes) and create
//! `agent-runtime-bundles/releases/<version>.json` at the next patch:
//! `packages/teammate`'s `version` owns major.minor, and the first release
//! of one takes the version as written. A revert is released again, as the
//! newest. The first release of a major pins its template contract
//! (`contracts/<major>.json`); a later release of that major with another
//! one fails. Every object is created once and never overwritten. The
//! workflow commits nothing, writes no database and rolls nothing out.

use gh_workflow::expr::typed::github;
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Push, Run, Step, Workflow, WorkflowDispatch,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::ActionsCheckout;
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

/// Pushes to `main` that touch these run the workflow: the files
/// `.#macro-agent-runtime` is built from (`nix/macro-box/_agent-runtime.nix`;
/// keep them in step with its filesets), less the package docs it leaves out.
/// A run whose derivation is released stops before building, so a broad
/// list only costs an evaluation.
const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("packages/teammate/**"),
    xtask_paths::repo_glob!("packages/muppet/**"),
    xtask_paths::repo_glob!("packages/agent-portrait/package.json"),
    xtask_paths::repo_glob!("packages/agent-portrait/src/**"),
    xtask_paths::repo_glob!("packages/observability/package.json"),
    xtask_paths::repo_glob!("packages/observability/src/**"),
    xtask_paths::repo_glob!("packages/sdk/package.json"),
    xtask_paths::repo_glob!("packages/sdk/tsconfig.json"),
    xtask_paths::repo_glob!("packages/sdk/tsconfig.build.json"),
    xtask_paths::repo_glob!("packages/sdk/scripts/build.ts"),
    xtask_paths::repo_glob!("packages/sdk/src/**"),
    xtask_paths::repo_glob!("packages/sdk/generated/**"),
    xtask_paths::repo_glob!("packages/starter-agent/package.json"),
    xtask_paths::repo_glob!("nix/macro-box/_agent-runtime.nix"),
    xtask_paths::repo_glob!("nix/macro-box/_agent.nix"),
    xtask_paths::repo_glob!("nix/macro-box/macro-box.nix"),
    // A nixpkgs or input bump can change the runtime's output too.
    xtask_paths::repo_glob!("flake.nix"),
    xtask_paths::repo_glob!("flake.lock"),
    xtask_paths::repo_glob!(".github/workflows/teammate-runtime-release.yml"),
    // `docNames` in `_agent-runtime.nix`, for the files of those names that
    // exist (an exclusion must match one); exclusions come last.
    xtask_paths::repo_glob!("!packages/teammate/**/AGENTS.md"),
    xtask_paths::repo_glob!("!packages/teammate/**/CLAUDE.md"),
    xtask_paths::repo_glob!("!packages/teammate/**/DESIGN.md"),
    xtask_paths::repo_glob!("!packages/teammate/**/PROMPTS.md"),
    xtask_paths::repo_glob!("!packages/muppet/**/AGENTS.md"),
    xtask_paths::repo_glob!("!packages/muppet/**/CLAUDE.md"),
    xtask_paths::repo_glob!("!packages/muppet/**/DESIGN.md"),
];

const ARTIFACT_DIR: xtask_paths::RuntimePath<'static> =
    xtask_paths::runtime_path!("target/teammate-runtime-release");

/// Build the workflow.
pub fn teammate_runtime_release() -> Workflow {
    let push = PATHS
        .iter()
        .fold(Push::default().add_branch("main"), |push, path| {
            push.add_path(*path)
        });
    Workflow::new("Teammate runtime release")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .push(push)
            .workflow_dispatch(WorkflowDispatch::default()))
        // One release at a time, none cancelled: a cancelled run could leave
        // a bundle without its release record until the next push. The
        // script still handles a patch another run took first.
        .concurrency(Concurrency::new("teammate-runtime-release").cancel_in_progress(false))
        .add_job("release", release())
}

/// The bucket and its credentials.
fn with_bucket(step: Step<Run>) -> Step<Run> {
    step.add_env(("NIX_CACHE_URL", vars::NIX_CACHE_URL))
        .add_env(("AWS_ACCESS_KEY_ID", vars::AWS_ACCESS_KEY))
        .add_env(("AWS_SECRET_ACCESS_KEY", vars::AWS_SECRET_ACCESS_KEY))
}

fn release() -> Job {
    Job::default()
        .name("Publish the teammate runtime release")
        .runs_on(runners::Runner::Mid.with_cache_tag("firecracker-image"))
        .timeout_minutes(120u32)
        .add_env(("ARTIFACT_DIR", ARTIFACT_DIR.as_str()))
        .add_step(
            ActionsCheckout::new("Checkout")
                .r#ref(github().sha())
                .persist_credentials(false)
                .step(),
        )
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix_with_cache())
        .add_step(with_bucket(
            Step::new("Publish the release unless its runtime is released")
                .run(concat!(
                    include_str!("scripts/agent_runtime_pack.sh"),
                    include_str!("scripts/agent_runtime_bundle.sh"),
                    include_str!("scripts/teammate_runtime_release.sh")
                ))
                .shell("bash")
                // Compares commits, so a re-run of an old run can't
                // release older code as a newer patch.
                .add_env(("GH_TOKEN", github().token())),
        ))
        .add_step(steps::teardown_nix())
}
