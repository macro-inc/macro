//! `Firecracker image release` — publishes the guest image that `main`
//! builds to the image release catalog, numbering it itself.
//!
//! On a push to `main` that touches the image's own Nix files ([`PATHS`]),
//! nightly (the image also bakes macrod, harnessd and the teammate runtime,
//! whose sources are most of the repository), or a dispatch from `main`
//! (`scripts/firecracker_image_release.sh`), for a commit on `main` that
//! descends from the newest release's: evaluate `.#macro-box-firecracker`'s
//! derivation and stop, without a build, when the newest release of its
//! `major.minor` has it. Otherwise build it and stop when that newest release
//! has the same files. Otherwise publish the files under
//! `firecracker-images/macro-box/<version>/` and create
//! `firecracker-images/releases/<version>.json` at the next patch:
//! `nix/macro-box/version.json` owns major.minor, and the first release of
//! one takes the version as written. Every object is created once and never
//! overwritten. The workflow commits nothing, writes no database and stages
//! nothing: each environment's control plane stages an image on its hosts
//! once a release channel there wants it.

use gh_workflow::expr::typed::github;
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Push, Schedule, Step, Workflow,
    WorkflowDispatch,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::ActionsCheckout;
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

/// Pushes to `main` that touch these run the workflow at once. Changes
/// elsewhere that reach the image (its Rust and TypeScript packages) are
/// released by the nightly run; a run whose derivation is released stops
/// before building.
const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("nix/macro-box/**"),
    xtask_paths::repo_glob!("flake.nix"),
    xtask_paths::repo_glob!("flake.lock"),
    xtask_paths::repo_glob!(".github/workflows/firecracker-image-release.yml"),
];

/// 06:00 UTC, after the day's merges.
const NIGHTLY: &str = "0 6 * * *";

/// Build the workflow.
pub fn firecracker_image_release() -> Workflow {
    let push = PATHS
        .iter()
        .fold(Push::default().add_branch("main"), |push, path| {
            push.add_path(*path)
        });
    Workflow::new("Firecracker image release")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .push(push)
            .add_schedule(Schedule::new(NIGHTLY))
            .workflow_dispatch(WorkflowDispatch::default()))
        // One release at a time, none cancelled: a cancelled run could leave
        // files without their release record until the next run. The script
        // still handles a patch another run took first.
        .concurrency(Concurrency::new("firecracker-image-release").cancel_in_progress(false))
        .add_job("release", release())
}

fn release() -> Job {
    Job::default()
        .name("Publish the guest image release")
        .runs_on(runners::Runner::Mid.with_cache_tag("firecracker-image"))
        .timeout_minutes(120u32)
        .add_step(
            ActionsCheckout::new("Checkout")
                .r#ref(github().sha())
                .persist_credentials(false)
                .step(),
        )
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix_with_cache())
        .add_step(
            Step::new("Publish the release unless its image is released")
                .run(include_str!("scripts/firecracker_image_release.sh"))
                .shell("bash")
                .add_env(("NIX_CACHE_URL", vars::NIX_CACHE_URL))
                .add_env(("AWS_ACCESS_KEY_ID", vars::AWS_ACCESS_KEY))
                .add_env(("AWS_SECRET_ACCESS_KEY", vars::AWS_SECRET_ACCESS_KEY))
                // Compares commits, so a re-run of an old run can't release
                // an older image as a newer patch.
                .add_env(("GH_TOKEN", github().token())),
        )
        .add_step(steps::teardown_nix())
}
