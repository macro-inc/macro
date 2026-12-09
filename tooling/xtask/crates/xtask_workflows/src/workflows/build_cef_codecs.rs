//! `Build CEF with codecs` — builds the CEF minimal distributions pinned in
//! `apps/web/tauri/desktop-cef/cef-codecs.json` with proprietary codecs
//! (H.264, HEVC, AAC) and publishes them as prerelease assets, one per Mac
//! architecture. The CEF CDN builds omit those codecs, so the macOS app could
//! not play most videos; the DMG builds fetch these assets instead. Generated
//! into `build_cef_codecs.yml`.
//!
//! It runs when the manifest changes on a PR, so a CEF upgrade builds its
//! distributions before the pin lands. An existing release asset skips the
//! build. On an opted-in main dispatch, it is staged for S3 after its SHA-256
//! matches the committed manifest.

use gh_workflow::expr::typed::{
    Bool, Expr, Flag, JobHandle, JobOutput, StepHandle, StepOutput, Str, cancelled, github, runner,
};
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, PullRequest, Step, Workflow, WorkflowDispatch,
};

use crate::workflows::actions::{ActionsDownloadArtifact, ActionsUploadArtifact};
use crate::workflows::releases_s3::Product;
use crate::workflows::{runners, steps};

#[cfg(test)]
mod test;

struct BuildOutputs {
    built: JobOutput<Flag>,
    release_tag: JobOutput<Str>,
}

const fn build_handle(id: &'static str) -> JobHandle<BuildOutputs> {
    JobHandle::new(
        id,
        BuildOutputs {
            built: JobOutput::new(id, "built"),
            release_tag: JobOutput::new(id, "release_tag"),
        },
    )
}

const BUILD_ARM: JobHandle<BuildOutputs> = build_handle("build-cef");
const BUILD_INTEL: JobHandle<BuildOutputs> = build_handle("build-cef-x86_64");

struct BuildStepOutputs {
    built: StepOutput<Flag>,
    release_tag: StepOutput<Str>,
}

const BUILD: StepHandle<BuildStepOutputs> = StepHandle::new(
    "build",
    BuildStepOutputs {
        built: StepOutput::new("build", "built"),
        release_tag: StepOutput::new("build", "release_tag"),
    },
);

/// Build the workflow.
pub fn build_cef_codecs() -> Workflow {
    Workflow::new("Build CEF with codecs")
        .on(Event::default()
            .pull_request(
                PullRequest::default()
                    .add_branch("main")
                    .add_path(xtask_paths::repo_glob!(
                        "apps/web/tauri/desktop-cef/cef-codecs.json"
                    ))
                    .add_path(xtask_paths::repo_glob!(
                        "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/build_cef_codecs.sh"
                    ))
                    .add_path(xtask_paths::repo_glob!(".github/workflows/build_cef_codecs.yml")),
            )
            .workflow_dispatch(WorkflowDispatch::default()))
        // One Chromium build per manifest at a time; never cancel a build hours in.
        .concurrency(
            Concurrency::new("build-cef-codecs").cancel_in_progress(false),
        )
        .add_job(BUILD_ARM, build_cef_job(BUILD_ARM, "aarch64", "arm64"))
        .add_job(BUILD_INTEL, build_cef_job(BUILD_INTEL, "x86_64", "x86_64"))
        .add_job("publish-cef-s3", publish_s3_job())
}

/// Build the distribution for `arch` (the manifest's key) on Apple silicon,
/// which cross-compiles the Intel one.
fn build_cef_job(build: JobHandle<BuildOutputs>, arch: &str, label: &str) -> Job {
    Job::default()
        .name(format!("Build CEF with proprietary codecs (macOS {label})"))
        // Each job publishes its own asset to the release.
        .permissions(Permissions {
            contents: Some(Level::Write),
            ..Default::default()
        })
        .runs_on(runners::Runner::MacOsArmLarge.to_string())
        // A full Chromium checkout and official build takes several hours.
        .timeout_minutes(1440u32)
        .cond(
            github().event_name().ne("pull_request").or(github()
                .event::<Str>("pull_request.head.repo.full_name")
                .eq(github().repository())),
        )
        .add_output(build.outputs.built.name(), BUILD.outputs.built.read())
        .add_output(
            build.outputs.release_tag.name(),
            BUILD.outputs.release_tag.read(),
        )
        .add_step(steps::checkout(false, false))
        .add_step(
            Step::new("Build and publish CEF")
                .run(include_str!("scripts/build_cef_codecs.sh"))
                .id(BUILD.id())
                .add_env(("STAGE_RELEASE_ASSET", Product::CefCodecs.condition()))
                .shell("bash")
                .add_env(("GH_TOKEN", github().token()))
                .add_env(("CEF_ARCH", arch))
                .add_env((
                    "TARGET_SHA",
                    github()
                        .event::<Str>("pull_request.head.sha")
                        .or_else(github().sha()),
                )),
        )
        .add_step(
            ActionsUploadArtifact::new("Upload CEF archive", format!("{}/out/", runner().temp()))
                .name(format!("cef-codecs-{arch}"))
                .if_no_files_found("ignore")
                .retention_days(1)
                .step()
                .if_condition(
                    Product::CefCodecs
                        .condition()
                        .and(BUILD.outputs.built.read().is_set()),
                ),
        )
}

fn has_artifact(build: JobHandle<BuildOutputs>) -> Expr<Bool> {
    build
        .result()
        .eq("success")
        .and(build.outputs.built.read().is_set())
}

fn publish_s3_job() -> Job {
    let product = Product::CefCodecs;
    let mut job = product
        .job()
        .add_needs(BUILD_ARM)
        .add_needs(BUILD_INTEL)
        .cond(
            (!cancelled())
                .and(product.condition())
                .and(has_artifact(BUILD_ARM).or(has_artifact(BUILD_INTEL))),
        )
        .add_step(steps::checkout_ref(github().sha()));
    for (build, arch) in [(BUILD_ARM, "aarch64"), (BUILD_INTEL, "x86_64")] {
        job = job.add_step(
            ActionsDownloadArtifact::new(&format!("Download CEF {arch} archive"))
                .name(format!("cef-codecs-{arch}"))
                .path("release-artifacts")
                .step()
                .if_condition(has_artifact(build)),
        );
    }
    let tag = has_artifact(BUILD_ARM).then_else(
        BUILD_ARM.outputs.release_tag.read(),
        BUILD_INTEL.outputs.release_tag.read(),
    );
    product.publish(job, tag, "release-artifacts")
}
