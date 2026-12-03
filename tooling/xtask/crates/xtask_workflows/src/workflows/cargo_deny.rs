//! `cargo deny check` — advisories/licenses/bans over the cloud-storage
//! workspace on PRs that touch manifests. Generated into `cargo_deny.yml`
//! (replaces the hand-written `cargo-deny.yml`).
//!
//! Advisories come from the live RustSec database, so one published against a
//! package already in `Cargo.lock` would fail every PR that touches Cargo
//! files until `main` changes. A PR therefore fails only on advisories against
//! packages it adds to `Cargo.lock` (`scripts/cargo_deny_new_advisories.ts`);
//! [`super::cargo_deny_advisories`] fails on the rest, daily on `main`.

use gh_workflow::expr::typed::{StepHandle, cancelled};
use gh_workflow::{Event, Job, Run, Step, Workflow, WorkflowCall, ZizmorRule};
use xtask_paths::RepoGlob;

use crate::workflows::actions::{ActionsCacheRestore, ActionsCacheSave, ActionsCheckout};
use crate::workflows::{runners, steps};

#[cfg(test)]
mod test;

/// The cargo-deny release both workflows run, and the SHA-256 of its
/// `x86_64-unknown-linux-musl` archive.
const CARGO_DENY_VERSION: &str = "0.19.8";
const CARGO_DENY_SHA256: &str = "70e769ae3872e34d45132b17040859175e11401dc12dddb0303e0b8c7d088f3f";

/// cargo-deny's arguments before `check`, in both workflows.
const DENY_ARGS: &str = "--all-features --manifest-path Cargo.toml";

/// Files whose change makes `PR CI` call this workflow.
pub const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("Cargo.toml"),
    xtask_paths::repo_glob!("crates/**/Cargo.toml"),
    xtask_paths::repo_glob!("services/**/Cargo.toml"),
    xtask_paths::repo_glob!("tooling/xtask/**/Cargo.toml"),
    xtask_paths::repo_glob!("Cargo.lock"),
    xtask_paths::repo_glob!("deny.toml"),
    xtask_paths::repo_glob!(".github/workflows/cargo_deny.yml"),
];

/// The bans/licenses/sources check; later steps read its outcome.
const BANS: StepHandle<()> = StepHandle::new("bans", ());

/// Build the workflow.
pub fn cargo_deny() -> Workflow {
    Workflow::new("cargo deny check")
        .on(Event::default().workflow_call(WorkflowCall::default()))
        .add_job("cargo-deny", cargo_deny_job())
}

fn cargo_deny_job() -> Job {
    let job = Job::default()
        .timeout_minutes(15u32)
        .runs_on(runners::Runner::Small.to_string())
        // `PR CI` checks out the PR's merge commit, whose first parent is the
        // base: the advisories step reads the base's `Cargo.lock` from it.
        .add_step(checkout().fetch_depth(2).step().zizmor_ignore(
            ZizmorRule::Artipacked,
            "cargo deny fetches git dependencies",
        ))
        .add_step(steps::setup_rust_light());
    add_install_cargo_deny(job)
        .add_step(deny("bans licenses sources").id(BANS.id()))
        .add_step(
            Step::new("cargo deny check advisories, for packages this PR adds")
                .run(steps::node_script(include_str!(
                    "scripts/cargo_deny_new_advisories.ts"
                )))
                .shell("bash")
                // Report advisories even when bans, licenses or sources fail,
                // as one `cargo deny check` did, but not when setup failed.
                .if_condition((!cancelled()).and(BANS.outcome().ne("skipped")))
                .add_env(("DENY_ARGS", DENY_ARGS))
                .add_env(("BASE_REV", "HEAD^1")),
        )
}

pub(crate) fn checkout() -> ActionsCheckout {
    ActionsCheckout::new("Checkout Repo")
}

/// Where the cargo-deny archive is cached between runs, as `actions/cache`
/// spells it and as the install script does.
const CACHE_DIR: &str = "~/.cache/cargo-deny";
const CACHE_DIR_IN_SCRIPT: &str = "$HOME/.cache/cargo-deny";

/// The cache entry: the archive's checksum names it, so a new release gets a
/// new entry and an entry can only hold the archive the install accepts.
fn cache_key() -> String {
    format!("cargo-deny-{CARGO_DENY_VERSION}-{CARGO_DENY_SHA256}")
}

/// The step that restores the cached archive.
const RESTORE: StepHandle<()> = StepHandle::new("restore-cargo-deny", ());

/// Put the pinned cargo-deny release on `PATH`, after checking its archive.
/// cargo-deny calls `cargo metadata`, so the toolchain comes first.
///
/// The archive comes from the Actions cache when it holds it, and otherwise
/// from GitHub's release download, retried with backoff because that download
/// fails now and then. A cache failure only costs the download.
pub(crate) fn add_install_cargo_deny(job: Job) -> Job {
    job.add_step(
        ActionsCacheRestore::new("Restore cargo-deny", CACHE_DIR, cache_key())
            .step()
            .id(RESTORE.id())
            .continue_on_error(true),
    )
    .add_step(install_cargo_deny())
    .add_step(
        ActionsCacheSave::new("Save cargo-deny", CACHE_DIR, cache_key())
            .step()
            .if_condition(
                ActionsCacheRestore::cache_hit_output(RESTORE.id())
                    .read()
                    .ne("true"),
            )
            .continue_on_error(true),
    )
}

fn install_cargo_deny() -> Step<Run> {
    Step::new("Install cargo-deny")
        .run(format!(
            indoc::indoc! {r#"
                set -euo pipefail
                name=cargo-deny-{version}-x86_64-unknown-linux-musl
                archive="{cache_dir}/$name.tar.gz"
                verify() {{ echo "{sha256}  $archive" | sha256sum --check --quiet; }}
                if [[ -f "$archive" ]] && verify; then
                  echo "cargo-deny {version} from the cache"
                else
                  mkdir -p "{cache_dir}"
                  curl -fsSL --retry 6 --retry-all-errors --connect-timeout 20 --max-time 60 --retry-max-time 300 \
                    -o "$archive" \
                    "https://github.com/EmbarkStudios/cargo-deny/releases/download/{version}/$name.tar.gz"
                  verify
                fi
                tar -xzf "$archive" -C "$RUNNER_TEMP"
                echo "$RUNNER_TEMP/$name" >> "$GITHUB_PATH"
            "#},
            version = CARGO_DENY_VERSION,
            sha256 = CARGO_DENY_SHA256,
            cache_dir = CACHE_DIR_IN_SCRIPT,
        ))
        .shell("bash")
}

/// `cargo deny check` with the given checks.
pub(crate) fn deny(checks: &str) -> Step<Run> {
    Step::new(format!("cargo deny check {checks}"))
        .run(format!("cargo-deny {DENY_ARGS} check {checks}"))
        .shell("bash")
}
