//! `Teammate runtime release` — publishes the agent teammate runtime to the
//! release catalog when `packages/teammate`'s `version` names a new release.
//!
//! On a push to `main` that touches the runtime's inputs ([`RUNTIME_PATHS`]),
//! or a dispatch from `main` to retry one, build `.#macro-agent-runtime`,
//! publish its bundle under `agent-runtime-bundles/<sha>/` (the same bundle
//! the Agent runtime rollout publishes), then create
//! `agent-runtime-bundles/releases/<version>.json`. Every object is created
//! once and never overwritten. A version already released is left as it is:
//! a later commit that builds the same runtime passes, one that builds a
//! different runtime under the same version fails
//! ([`super::check_teammate_runtime_version`] asks for the bump in the PR).
//! The workflow writes no database and rolls nothing out.

use gh_workflow::expr::typed::github;
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Push, Run, Step, Workflow, WorkflowDispatch,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::ActionsCheckout;
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

/// The files `.#macro-agent-runtime` is built from
/// (`nix/macro-box/_agent-runtime.nix`), then `$extra`. Keep them in step with
/// its filesets.
macro_rules! runtime_paths {
    ($($extra:literal),* $(,)?) => {
        &[
            xtask_paths::repo_glob!("packages/teammate/**"),
            xtask_paths::repo_glob!("packages/muppet/**"),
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
            $(xtask_paths::repo_glob!($extra),)*
        ]
    };
}
pub(crate) use runtime_paths;

/// The runtime's inputs.
pub const RUNTIME_PATHS: &[RepoGlob<'static>] = runtime_paths!();

/// Pushes to `main` that touch these run the workflow.
const PATHS: &[RepoGlob<'static>] =
    runtime_paths!(".github/workflows/teammate-runtime-release.yml");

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
        // a bundle without its release record until the next push.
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
            Step::new("Publish the release unless its version is released")
                .run(concat!(
                    include_str!("scripts/agent_runtime_bundle.sh"),
                    include_str!("scripts/teammate_runtime_release.sh")
                ))
                .shell("bash"),
        ))
        .add_step(steps::teardown_nix())
}
