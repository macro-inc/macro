//! Publish `.#local-stack-binaries` and the macro-box Docker images to the
//! private S3 Nix cache.
//!
//! Sibling of the deploy pipeline on purpose: a cache miss or a failed `nix
//! copy` must not hold or fail `deploy_on_push` / `release-production`. The
//! ten deploy packages this aggregate reuses are already pushed by
//! `build-service-binaries`; this workflow exists for the five local-only
//! closures and the `buildEnv` wrapper. Cursor Cloud's `.cursor` scripts
//! substitute them from the cache instead of compiling. Generated into
//! `push_local_stack_binaries.yml`.
//!
//! The `images` job pushes `.#macro-box-docker` and `.#macro-box-agent-docker`
//! (the computer images `run_local --computers docker` streams into Docker)
//! with their whole closure, so a machine that substitutes from the cache
//! builds neither the guest's Rust nor its NixOS system. It is its own job so
//! the images never push the binaries build toward its timeout.
//!
//! Runs hourly from main, not on every push. A build that changes Rust takes
//! about 30 minutes and main takes several pushes in that time, so a run per
//! push cancelled the one before it and most main commits showed a cancelled
//! check. Hourly, the cache trails main by up to an hour plus the build.

use gh_workflow::expr::typed::github;
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Schedule, Workflow, WorkflowDispatch,
};

use crate::workflows::{runners, steps};

/// Off the hour, when GitHub delays fewer scheduled runs.
const HOURLY: &str = "17 * * * *";

/// Ends a stuck build. GitHub keeps one waiting run per concurrency group and
/// cancels it when a newer one queues, so a build that outlasts the next tick
/// risks a cancelled run. The longest successful build took 69 minutes.
const TIMEOUT_MINUTES: u32 = 110;

/// Build the workflow.
pub fn push_local_stack_binaries() -> Workflow {
    Workflow::new("Push local stack binaries")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .add_schedule(Schedule::new(HOURLY))
            .workflow_dispatch(WorkflowDispatch::default()))
        // Never cancel a build in progress. The next tick or dispatch waits
        // for it (a newer one replaces a waiting one) and builds only what
        // changed.
        .concurrency(
            Concurrency::new(format!("{}-{}", github().workflow(), github().git_ref()))
                .cancel_in_progress(false),
        )
        .add_job("push", push_job())
        .add_job("images", images_job())
}

fn push_job() -> Job {
    Job::default()
        .name("Build and push local-stack-binaries")
        .runs_on(runners::Runner::Mid.to_string())
        .timeout_minutes(TIMEOUT_MINUTES)
        .add_step(steps::checkout_v4())
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix_with_cache())
        .add_step(steps::nix_build(
            "Build local stack binaries",
            "\".#local-stack-binaries\"",
            "Local stack binaries realised into /nix/store.",
        ))
        .add_step(steps::push_nix_cache(".#local-stack-binaries"))
        .add_step(steps::teardown_nix())
}

/// The computer images, built in one `nix build` as `run_local` builds them.
/// Unquoted: `.#` needs no quoting, and the push step word-splits the list.
const IMAGES: &str = ".#macro-box-docker .#macro-box-agent-docker";

/// The images and the guest's compiled third-party deps: a build-time input,
/// not in the images' closure, that a branch changing only guest crates still
/// reuses.
const IMAGES_AND_GUEST_DEPS: &str =
    ".#macro-box-docker .#macro-box-agent-docker .#macro-box-macrod.cargoArtifacts";

fn images_job() -> Job {
    Job::default()
        .name("Build and push macro-box images")
        .runs_on(runners::Runner::Mid.to_string())
        .timeout_minutes(TIMEOUT_MINUTES)
        .add_step(steps::checkout_v4())
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix_with_cache())
        .add_step(steps::nix_build(
            "Build the macro-box images",
            IMAGES,
            "macro-box images realised into /nix/store.",
        ))
        .add_step(steps::push_nix_cache(IMAGES_AND_GUEST_DEPS))
        .add_step(steps::teardown_nix())
}
