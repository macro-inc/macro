//! `check tauri lockfiles` — keeps both Tauri Cargo workspaces' lockfiles in step
//! with their manifests. The macOS release builds the desktop-cef workspace,
//! whose lockfile drifts silently when a shared `src-tauri` dependency changes;
//! this catches it on the PR instead of the next release.
//!
//! Plain Cargo answers that from the registry index, without a Nix store, so it
//! takes the same time on any runner. The offline Nix resolve also proves the
//! vendored sources build, which only a lockfile or Nix change can break, so it
//! runs only for those.
//! Generated into `check_tauri_lockfiles.yml`.

use gh_workflow::expr::typed::{Flag, JobHandle, JobOutput, StepHandle, StepOutput, Str, input};
use gh_workflow::{
    Event, Job, Level, Permissions, Step, Use, Workflow, WorkflowCall, WorkflowInput,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::DornyPathsFilter;
use crate::workflows::{runners, steps, vars};

/// Files whose change makes `PR CI` call this workflow.
pub const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("apps/web/tauri/**"),
    xtask_paths::repo_glob!("crates/**/Cargo.toml"),
    xtask_paths::repo_glob!("Cargo.toml"),
    xtask_paths::repo_glob!("nix/tauri-desktop.nix"),
    xtask_paths::repo_glob!("flake.nix"),
    xtask_paths::repo_glob!("flake.lock"),
    xtask_paths::repo_glob!(".github/workflows/check_tauri_lockfiles.yml"),
];

/// Files whose change makes `check tauri lockfiles` also run offline Nix
/// vendoring resolution. Shared with `train_static` so non-PR callers can
/// evaluate the filter against their own checkpoint base without needing
/// `dorny/paths-filter` to fetch `origin/main` on a credential-free checkout.
pub const VENDORING_PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("apps/web/tauri/Cargo.lock"),
    xtask_paths::repo_glob!("apps/web/tauri/desktop-cef/Cargo.lock"),
    xtask_paths::repo_glob!("nix/tauri-desktop.nix"),
    xtask_paths::repo_glob!("flake.nix"),
    xtask_paths::repo_glob!("flake.lock"),
    xtask_paths::repo_glob!(".github/workflows/check_tauri_lockfiles.yml"),
];

pub(crate) const RUN_VENDORING_INPUT: &str = "run_vendoring";
struct CheckTauriLockfilesOutputs {
    /// Whether a lockfile or Nix input of the vendored sources changed.
    vendoring_inputs: JobOutput<Flag>,
}

const CHECK_TAURI_LOCKFILES: JobHandle<CheckTauriLockfilesOutputs> = JobHandle::new(
    "check-tauri-lockfiles",
    CheckTauriLockfilesOutputs {
        vendoring_inputs: JobOutput::new("check-tauri-lockfiles", "vendoring_inputs"),
    },
);

struct FilterOutputs {
    /// The `vendoring_inputs` filter's match.
    vendoring_inputs: StepOutput<Flag>,
}

const FILTER: StepHandle<FilterOutputs> = StepHandle::new(
    "filter",
    FilterOutputs {
        vendoring_inputs: StepOutput::new("filter", "vendoring_inputs"),
    },
);

/// Build the workflow.
pub fn check_tauri_lockfiles() -> Workflow {
    Workflow::new("check tauri lockfiles")
        .permissions(Permissions {
            contents: Some(Level::Read),
            // The path filter lists the pull request's files, which a private
            // repository answers only with this.
            pull_requests: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_call(
            WorkflowCall::default().add_input(
                RUN_VENDORING_INPUT,
                WorkflowInput::string()
                    .description(
                        "Optional precomputed vendoring flag ('true' or 'false'); when empty, runs dorny/paths-filter",
                    )
                    .required(false)
                    .default(""),
            ),
        ))
        .add_job(CHECK_TAURI_LOCKFILES, check_tauri_lockfiles_job())
        .add_job("check-tauri-vendoring", check_tauri_vendoring_job())
}

fn check_tauri_lockfiles_job() -> Job {
    let override_flag = input::<Str>(RUN_VENDORING_INPUT);
    let vendoring_output = override_flag
        .clone()
        .eq("true")
        .or(override_flag
            .eq("")
            .and(FILTER.outputs.vendoring_inputs.read().is_set()))
        .then_else("true", "false");

    Job::default()
        .timeout_minutes(10u32)
        .name("check Tauri lockfiles")
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .add_output(
            CHECK_TAURI_LOCKFILES.outputs.vendoring_inputs.name(),
            vendoring_output,
        )
        .add_step(steps::checkout(false, false))
        .add_step(vendoring_inputs_filter())
        .add_step(steps::setup_rust_light())
        .add_step(
            Step::new("Check lockfiles match their manifests").run(indoc::indoc! {r#"
                cargo update --workspace --locked --manifest-path apps/web/tauri/Cargo.toml
                cargo update --workspace --locked --manifest-path apps/web/tauri/desktop-cef/Cargo.toml
            "#}),
        )
}

fn vendoring_inputs_filter() -> Step<Use> {
    let mut filters = String::from("vendoring_inputs:\n");
    for glob in VENDORING_PATHS {
        filters.push_str(&format!("  - '{}'\n", glob.as_str()));
    }
    DornyPathsFilter::new("Filter changed paths", filters)
        .step()
        .id(FILTER.id())
        .if_condition(input::<Str>(RUN_VENDORING_INPUT).eq(""))
}

fn check_tauri_vendoring_job() -> Job {
    Job::default()
        .timeout_minutes(45u32)
        .name("check Tauri vendoring")
        .add_needs(CHECK_TAURI_LOCKFILES)
        .cond(
            CHECK_TAURI_LOCKFILES
                .outputs
                .vendoring_inputs
                .read()
                .is_set(),
        )
        .runs_on(runners::Runner::Small.with_cache_tag(vars::NIX_CHECKS_CACHE_TAG))
        .add_step(steps::checkout(false, false))
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix())
        .add_step(
            Step::new("Resolve Tauri lockfiles offline")
                .run("nix build --no-link -L .#checks.x86_64-linux.tauri-cargo-lockfiles"),
        )
        .add_step(steps::teardown_nix())
}
