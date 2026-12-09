//! `Build Desktop on Tag` — orchestrator workflow that triggers the AppImage,
//! the Apple silicon and Intel DMG, and the Windows installer builds in
//! parallel when a release tag is pushed. Also supports manual dispatch.
//! Generated into `build_desktop_on_tag.yml`.
//!
//! Every platform publishes on its own. Each attaches its installer to the
//! versioned release as soon as it builds ([`PLATFORMS`]); `publish-release`
//! then signs the updates of every platform that got there and writes them to
//! the update feed, and runs when at least one did. The Mac apps join the feed
//! only once the macOS release QA job ([`super::desktop_qa_macos`]) passes. A
//! platform that failed is left out of the feed and keeps its previous
//! download link; rerunning its jobs adds it to that version's feed.
//!
//! The Intel DMG runs only once the tag pins its CEF codec build
//! (`scripts/decide_intel_desktop.sh`); Windows publishes only when its
//! installed app launches and it may be published.
//!
//! The reusable job definitions live in [`super::build_appimage_on_tag`],
//! [`super::build_dmg_on_tag`] and [`super::desktop_windows`].

use gh_workflow::expr::typed::{
    Bool, Expr, Flag, JobHandle, JobOutput, StepHandle, StepOutput, Str, cancelled, github, input,
};
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Push, Run, Step, Workflow, WorkflowDispatch,
    WorkflowInput,
};

use crate::workflows::actions::{ActionsDownloadArtifact, ActionsUploadArtifact};
use crate::workflows::build_dmg_on_tag::MacArch;
use crate::workflows::releases_s3::Product;
use crate::workflows::{
    build_appimage_on_tag, build_dmg_on_tag, desktop_qa_macos, desktop_windows, steps, vars,
};

#[cfg(test)]
mod test;

const PUBLISH_RELEASE: JobHandle<()> = JobHandle::new("publish-release", ());

/// The ref `resolve-ref` resolved, so every build job checks out the same commit.
struct ResolveRefOutputs {
    /// The git ref every build and publish job checks out.
    git_ref: JobOutput<Str>,
    /// Whether this run builds the Intel Mac app.
    intel: JobOutput<Flag>,
}

/// The `resolve-ref` job.
const RESOLVE_REF: JobHandle<ResolveRefOutputs> = JobHandle::new(
    "resolve-ref",
    ResolveRefOutputs {
        git_ref: JobOutput::new("resolve-ref", "ref"),
        intel: JobOutput::new("resolve-ref", "intel"),
    },
);

struct ResolveOutputs {
    /// The resolved ref, behind `RESOLVE_REF.outputs.git_ref`.
    git_ref: StepOutput<Str>,
}

/// The [`resolve_ref_step`] step.
const RESOLVE: StepHandle<ResolveOutputs> = StepHandle::new(
    "resolve",
    ResolveOutputs {
        git_ref: StepOutput::new("resolve", "ref"),
    },
);

struct DecideIntelOutputs {
    /// `true` when this run builds the Intel Mac app.
    intel: StepOutput<Flag>,
}

/// The [`decide_intel_step`] step.
const DECIDE_INTEL: StepHandle<DecideIntelOutputs> = StepHandle::new(
    "intel",
    DecideIntelOutputs {
        intel: StepOutput::new("intel", "intel"),
    },
);

/// Room for both notarizations on top of a build that takes about two hours,
/// while the update feed, which waits for it, still lands before `Desktop
/// Release Watch` looks for the signatures (`DEADLINE_HOURS`, four). Apple
/// silicon's job keeps GitHub's default.
const INTEL_DMG_TIMEOUT_MINUTES: u32 = 180;

/// A platform the release publishes on its own.
struct Platform {
    /// The job that attaches its installer to the versioned release.
    publish: JobHandle<()>,
    /// That job's name.
    name: &'static str,
    /// Its build's workflow artifact, before `-<safe tag>`. The publish jobs
    /// attach every file of the artifacts they download to the release, so
    /// they download these by name, never the Windows frontend, an
    /// unpublished installer or the QA results.
    artifact: &'static str,
    /// A Mac app joins the update feed only once the Apple silicon app passed
    /// QA. Intel has no QA of its own.
    mac: bool,
}

const LINUX: Platform = Platform {
    publish: JobHandle::new("publish-linux", ()),
    name: "Publish Linux installer",
    artifact: build_appimage_on_tag::APPIMAGE_ARTIFACT,
    mac: false,
};

const MAC: Platform = Platform {
    publish: JobHandle::new("publish-macos", ()),
    name: "Publish macOS installer",
    artifact: MacArch::Aarch64.artifact(),
    mac: true,
};

const MAC_INTEL: Platform = Platform {
    publish: JobHandle::new("publish-macos-x86_64", ()),
    name: "Publish macOS installer (Intel)",
    artifact: MacArch::X86_64.artifact(),
    mac: true,
};

const WINDOWS: Platform = Platform {
    publish: JobHandle::new("publish-windows", ()),
    name: "Publish Windows installer",
    artifact: desktop_windows::RELEASE_ARTIFACT,
    mac: false,
};

/// Every platform, each published whichever of the others fail.
const PLATFORMS: [Platform; 4] = [LINUX, MAC, MAC_INTEL, WINDOWS];

fn resolved_ref() -> Expr<Str> {
    RESOLVE_REF.outputs.git_ref.read()
}

/// The dispatch override, else the pushed tag, else the selected ref.
fn desktop_ref() -> Expr<Str> {
    let event_ref = github()
        .event::<Str>("ref_type")
        .eq("tag")
        .then_else(github().event::<Str>("ref"), github().ref_name());
    input::<Str>("ref").or_else(event_ref)
}

/// Build the workflow.
pub fn build_desktop_on_tag() -> Workflow {
    Workflow::new("Build Desktop on Tag")
        .on(desktop_events())
        .concurrency(
            Concurrency::new(format!("desktop-{}", desktop_ref())).cancel_in_progress(true),
        )
        .add_job(RESOLVE_REF, resolve_ref())
        .add_job(
            build_appimage_on_tag::BUILD_APPIMAGE,
            build_appimage_on_tag::build_appimage_job(resolved_ref()).add_needs(RESOLVE_REF),
        )
        .add_job(
            build_dmg_on_tag::BUILD_DMG,
            build_dmg_on_tag::build_dmg_job(resolved_ref(), MacArch::Aarch64)
                .add_needs(RESOLVE_REF),
        )
        .add_job(
            build_dmg_on_tag::BUILD_DMG_X86_64,
            build_dmg_on_tag::build_dmg_job(resolved_ref(), MacArch::X86_64)
                .add_needs(RESOLVE_REF)
                .cond(RESOLVE_REF.outputs.intel.read().is_set())
                // The update feed waits for this job, so a stuck Intel build
                // must not hold the other platforms' updates for GitHub's six
                // hours.
                .timeout_minutes(INTEL_DMG_TIMEOUT_MINUTES),
        )
        .add_job(
            desktop_windows::WINDOWS_FRONTEND,
            desktop_windows::frontend_job(resolved_ref(), desktop_windows::Purpose::Release)
                .add_needs(RESOLVE_REF),
        )
        .add_job(
            desktop_windows::BUILD_WINDOWS,
            desktop_windows::windows_job(resolved_ref(), desktop_windows::Purpose::Release)
                .add_needs(RESOLVE_REF)
                .add_needs(desktop_windows::WINDOWS_FRONTEND),
        )
        .add_job(
            desktop_windows::LAUNCH_WINDOWS,
            desktop_windows::launch_job(resolved_ref(), desktop_windows::Purpose::Release)
                .add_needs(RESOLVE_REF)
                .add_needs(desktop_windows::BUILD_WINDOWS),
        )
        // Each installer reaches the release as soon as its build succeeds.
        // Updater signing needs Doppler, Apple, and the stable channel; none
        // of that, nor another platform's build, may stand between a green
        // build and its download.
        .add_job(
            LINUX.publish,
            publish_installer_job(&LINUX).add_needs(build_appimage_on_tag::BUILD_APPIMAGE),
        )
        .add_job(
            MAC.publish,
            publish_installer_job(&MAC).add_needs(build_dmg_on_tag::BUILD_DMG),
        )
        .add_job(
            MAC_INTEL.publish,
            publish_installer_job(&MAC_INTEL).add_needs(build_dmg_on_tag::BUILD_DMG_X86_64),
        )
        .add_job(
            WINDOWS.publish,
            publish_installer_job(&WINDOWS)
                .add_needs(desktop_windows::BUILD_WINDOWS)
                .add_needs(desktop_windows::LAUNCH_WINDOWS)
                // Only an installer that may be published was uploaded for
                // the release.
                .cond(
                    desktop_windows::BUILD_WINDOWS
                        .outputs
                        .publish
                        .read()
                        .is_set(),
                ),
        )
        // The signed DMG must launch and pass QA before any installed Mac app
        // is offered it. Its installer still reaches the versioned release.
        .add_job(
            desktop_qa_macos::QA_RELEASE,
            desktop_qa_macos::qa_release_job(resolved_ref())
                .add_needs(RESOLVE_REF)
                .add_needs(build_dmg_on_tag::BUILD_DMG),
        )
        .add_job(PUBLISH_RELEASE, publish_desktop_job())
        .add_job("publish-s3", publish_s3_job())
}

/// Attaches `platform`'s installer to the versioned release. Its default
/// `success()` condition runs it only when its build succeeded.
fn publish_installer_job(platform: &Platform) -> Job {
    build_appimage_on_tag::publish_job(
        resolved_ref(),
        xtask_paths::runtime_path!("release-artifacts/*"),
        Some(&artifact_name(platform)),
    )
    .name(platform.name)
    .add_needs(RESOLVE_REF)
}

/// `platform`'s build artifact in this run.
fn artifact_name(platform: &Platform) -> String {
    format!(
        "{}-{}",
        platform.artifact,
        steps::ARTIFACT_METADATA.outputs.safe_tag.read()
    )
}

/// `platform`'s update may join the feed: its installer reached the release,
/// and a Mac app passed QA.
fn in_feed(platform: &Platform) -> Expr<Bool> {
    let published = platform.publish.result().eq("success");
    if platform.mac {
        published.and(desktop_qa_macos::QA_RELEASE.result().eq("success"))
    } else {
        published
    }
}

/// Signs the updates of every platform [`in_feed`] and promotes them to the
/// update feed. It waits for every platform, and runs when any one may join.
fn publish_desktop_job() -> Job {
    let [first, rest @ ..] = &PLATFORMS;
    let any_platform = rest
        .iter()
        .fold(in_feed(first), |any, platform| any.or(in_feed(platform)));

    let mut job = Job::default()
        .name("Sign and publish desktop updates")
        .runs_on("ubuntu-latest")
        // Serialize channel promotion across tags; an older build cannot win a race.
        .concurrency(Concurrency::new("desktop-stable-publish").cancel_in_progress(false))
        // A wedged signer must not hold the channel lock, and must not sit long
        // enough for the runner to be reaped with its logs still unuploaded.
        .timeout_minutes(20u32)
        .add_needs(RESOLVE_REF)
        .add_needs(desktop_qa_macos::QA_RELEASE);
    for platform in &PLATFORMS {
        job = job.add_needs(platform.publish.id());
    }

    let mut job = job
        // With no `!cancelled()` of its own, the default `success()` would
        // skip it whenever any platform failed or was skipped.
        .cond(
            (!cancelled())
                .and(RESOLVE_REF.result().eq("success"))
                .and(any_platform)
                .and(resolved_ref().starts_with("refs/tags/v")),
        )
        .permissions(Permissions {
            contents: Some(Level::Write),
            ..Default::default()
        })
        .add_step(steps::checkout_ref(resolved_ref()))
        .add_step(steps::setup_nix())
        .add_step(steps::derive_artifact_metadata(resolved_ref()));
    for platform in &PLATFORMS {
        job = job.add_step(
            ActionsDownloadArtifact::new(&format!("Download {}", platform.artifact))
                .name(artifact_name(platform))
                .path("release-artifacts")
                .step()
                .if_condition(in_feed(platform)),
        );
    }
    job.add_step(
        Step::new("Sign updater artifacts")
            .run(include_str!("scripts/sign_desktop_updates.sh"))
            .shell("bash")
            .add_env(("DOPPLER_TOKEN", vars::MACOS_RELEASE_DOPPLER_TOKEN))
            .add_env(("GH_TOKEN", github().token()))
            .add_env(("RELEASE_TAG", steps::ARTIFACT_METADATA.outputs.tag.read()))
            .add_env(("RELEASE_REPOSITORY", github().repository())),
    )
    .add_step(
        Step::new("Publish desktop release and update feed")
            .run(include_str!("scripts/publish_desktop_updates.sh"))
            .shell("bash")
            .add_env(("GH_TOKEN", github().token()))
            .add_env(("RELEASE_TAG", steps::ARTIFACT_METADATA.outputs.tag.read()))
            .add_env(("RELEASE_REPOSITORY", github().repository())),
    )
    .add_step(
        Step::new("Publish stable download links")
            .run(include_str!("scripts/publish_desktop_download_links.sh"))
            .shell("bash")
            .add_env(("GH_TOKEN", github().token()))
            .add_env(("RELEASE_REPOSITORY", github().repository())),
    )
    .add_step(
        ActionsUploadArtifact::new("Upload signed desktop artifacts", "release-artifacts/")
            .name(signed_artifact_name())
            .retention_days(1)
            .if_no_files_found("error")
            .step()
            .if_condition(publish_s3_condition()),
    )
    // No Teardown Nix here. This job runs on a hosted runner with no /nix cache
    // volume to unmount, where the teardown's `fuser -km /nix` kills the runner
    // process itself — the job dies with "lost communication with the server"
    // and its logs are never uploaded.
}

fn publish_s3_condition() -> Expr<Bool> {
    Product::Desktop
        .condition()
        .and(resolved_ref().eq(github().git_ref()))
}

fn signed_artifact_name() -> String {
    format!(
        "desktop-signed-release-artifacts-{}",
        steps::ARTIFACT_METADATA.outputs.safe_tag.read()
    )
}

fn publish_s3_job() -> Job {
    let product = Product::Desktop;
    let job = product
        .job()
        .add_needs(RESOLVE_REF)
        .add_needs(PUBLISH_RELEASE)
        .cond(publish_s3_condition())
        .add_step(steps::checkout_ref(resolved_ref()))
        .add_step(steps::derive_artifact_metadata(resolved_ref()))
        .add_step(
            ActionsDownloadArtifact::new("Download signed desktop artifacts")
                .name(signed_artifact_name())
                .path("release-artifacts")
                .step(),
        );
    product.publish(
        job,
        steps::ARTIFACT_METADATA.outputs.tag.read(),
        "release-artifacts",
    )
}

fn desktop_events() -> Event {
    Event::default()
        .push(Push::default().add_tag(build_appimage_on_tag::DESKTOP_TAG_PATTERN))
        .workflow_dispatch(workflow_dispatch())
}

fn workflow_dispatch() -> WorkflowDispatch {
    WorkflowDispatch::default().add_input(
        "ref",
        WorkflowInput::string().description(
            "Optional release tag override (v* or refs/tags/v*). Leave empty to build the branch or tag selected for this workflow run.",
        ),
    )
}

fn resolve_ref() -> Job {
    Job::default()
        .cond(
            github()
                .event_name()
                .eq("workflow_dispatch")
                .or(github().event_name().eq("push"))
                .or(github()
                    .event_name()
                    .eq("create")
                    .and(github().event::<Str>("ref_type").eq("tag"))),
        )
        .name("Resolve build ref")
        .runs_on("ubuntu-latest")
        .add_output(
            RESOLVE_REF.outputs.git_ref.name(),
            RESOLVE.outputs.git_ref.read(),
        )
        .add_output(
            RESOLVE_REF.outputs.intel.name(),
            DECIDE_INTEL.outputs.intel.read(),
        )
        .add_step(resolve_ref_step())
        .add_step(decide_intel_step())
}

fn decide_intel_step() -> Step<Run> {
    Step::new("Decide Intel Mac build")
        .run(include_str!("scripts/decide_intel_desktop.sh"))
        .id(DECIDE_INTEL.id())
        .shell("bash")
        .add_env(("BUILD_REF", RESOLVE.outputs.git_ref.read()))
        .add_env(("GH_TOKEN", github().token()))
}

fn resolve_ref_step() -> Step<Run> {
    Step::new("Resolve ref")
        .run(include_str!("scripts/resolve_desktop_ref.sh"))
        .id(RESOLVE.id())
        .shell("bash")
        .add_env(("EVENT_NAME", github().event_name()))
        .add_env(("INPUT_REF", input::<Str>("ref")))
        .add_env(("GITHUB_EVENT_REF", github().event::<Str>("ref")))
        .add_env(("GITHUB_EVENT_REF_TYPE", github().event::<Str>("ref_type")))
        .add_env(("SELECTED_REF", github().git_ref()))
}
