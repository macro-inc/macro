//! `iOS Native Check` — merge gate for PRs that change native iOS (Tauri)
//! code, as a job of the web app PR checks so that `CI gate` (the required
//! status) covers it without a ruleset change. Web
//! bundles ship over the air, but native changes only reach users through
//! the App Store, so a PR whose bundle depends on new native code must not
//! merge before Apple has approved that native build; the prod deploy that
//! ships the bundle releases it (`ios-app-store.mjs publish`). The gate:
//!
//! 1. Detects native changes: a path filter over `apps/web/tauri/**`,
//!    minus what never reaches the iOS binary (anything Android-only by
//!    name, the desktop updater manifest, editor config, Markdown) — the same
//!    exclusions as the native tree hash in `scripts/ios_native_tree.sh` —
//!    or a bump of the client cache wasm package version
//!    (`crates/client/cache-wasm/Cargo.toml`): the app compiles the cache
//!    crates natively, and that version is the team's "this cache change
//!    must ship" signal, so the bump counts as native while other edits
//!    under `crates/client` don't. The filter needs dorny's `every`
//!    quantifier: with the default `some` a negated pattern matches every
//!    file outside it, i.e. everything.
//! 2. Verifies the PR bumped the iOS release numbers (`just ios-bump`):
//!    marketing version, build number, and `min-native-build.json`.
//! 3. Asks the App Store Connect API whether Apple approved exactly that
//!    version + build (held for release, or live), built from the native
//!    tree this PR's current merge result has (fetched through the API, so
//!    native code that landed on main after the release also fails it, even
//!    on a re-run: the approved build lacks it), and fails with instructions
//!    otherwise — add the `ios-update` label to run the `iOS App Store
//!    Release` workflow and wait for Apple's approval; `iOS Release Watch`
//!    re-runs this job once Apple approves.
//!
//! The App Store Connect key comes from Doppler: `ios-release/prd_asc_read`
//! via the `IOS_ASC_READ_DOPPLER_TOKEN` secret, which `PR CI` passes this
//! workflow by name. That config holds only a read-only App Store Connect key
//! (the gate only reads apps, builds and App Store versions); the release key
//! in `ios-release/prd` (`IOS_RELEASE_DOPPLER_TOKEN`) never reaches PR code.
//!
//! The `skip-ios-update` label bypasses the gate for tauri changes that don't
//! break the native/web contract; the `Native Check Label` workflow
//! re-runs this job when that label is added or removed. The labels are read
//! through the API at run time, not from `github.event`: a re-run keeps the
//! payload of the event that started the run, so the event's label list is
//! stale by then. The job name must stay stable: the release workflow, the
//! watcher and that label workflow find the job by it.

use gh_workflow::expr::typed::{
    Bool, Expr, Flag, JobHandle, StepHandle, StepOutput, Str, cancelled, github, to_json,
    whole_steps,
};
use gh_workflow::{Job, Level, Permissions, Run, Step, Use};

use crate::workflows::actions::{ActionsGithubScript, DornyPathsFilter, OvenShSetupBun};
use crate::workflows::{runners, vars};

/// The job in the web app check workflow.
pub(super) const JOB: JobHandle<()> = JobHandle::new("ios-native-check", ());
/// The job's display name (a check run name).
pub(super) const JOB_NAME: &str = "iOS Native Check";
/// The one secret this job reads; the workflow declares it for `PR CI` to pass.
pub(crate) const SECRET: &str = "IOS_ASC_READ_DOPPLER_TOKEN";
/// The `ios-release` Doppler config holding only the read-only key.
const ASC_READ_CONFIG: &str = "prd_asc_read";

struct NativeFilterOutputs {
    /// Whether the path filter matched native iOS code.
    ios_native: StepOutput<Flag>,
}

const NATIVE_FILTER: StepHandle<NativeFilterOutputs> = StepHandle::new(
    "native-filter",
    NativeFilterOutputs {
        ios_native: StepOutput::new("native-filter", "ios_native"),
    },
);

struct CacheWasmOutputs {
    /// Whether the client cache wasm version moved against the base.
    bumped: StepOutput<Flag>,
    /// The base commit the merge result was built on.
    base_sha: StepOutput<Str>,
}

const CACHE_WASM: StepHandle<CacheWasmOutputs> = StepHandle::new(
    "cache-wasm",
    CacheWasmOutputs {
        bumped: StepOutput::new("cache-wasm", "bumped"),
        base_sha: StepOutput::new("cache-wasm", "base_sha"),
    },
);

struct LabelsOutputs {
    /// Whether the PR carries the `skip-ios-update` label.
    skip: StepOutput<Flag>,
}

const LABELS: StepHandle<LabelsOutputs> = StepHandle::new(
    "labels",
    LabelsOutputs {
        skip: StepOutput::new("labels", "skip"),
    },
);

/// Native iOS code changed: the path filter matched, or the cache wasm
/// version moved against the base branch.
fn native_changed() -> Expr<Bool> {
    NATIVE_FILTER
        .outputs
        .ios_native
        .read()
        .is_set()
        .or(CACHE_WASM.outputs.bumped.read().is_set())
}

pub(super) fn job() -> Job {
    Job::default()
        .name(JOB_NAME)
        .timeout_minutes(10u32)
        .runs_on(runners::Runner::TinyNoCache.to_string())
        // Reads the PR and base branch; updates one gate-status comment on same-repo PRs.
        .permissions(
            Permissions::default()
                .contents(Level::Read)
                .pull_requests(Level::Write),
        )
        // Shallow: the path filter uses the API, and the bump check fetches
        // the base branch itself, only when it runs.
        .add_step(super::checkout("Checkout Repo", false).id("checkout"))
        .add_step(paths_filter())
        .add_step(cache_wasm_version_bump())
        .add_step(read_labels())
        .add_step(setup_bun())
        .add_step(verify_bump())
        .add_step(fetch_credentials())
        .add_step(require_approved_version())
        .add_step(skip_notice())
        .add_step(pr_comment())
}

fn gated() -> Expr<Bool> {
    native_changed().and(LABELS.outputs.skip.read().is_unset())
}

fn paths_filter() -> Step<Use> {
    DornyPathsFilter::new(
        "Detect native iOS changes",
        // Mirror NATIVE_TREE_EXCLUDE in scripts/ios_native_tree.sh: paths
        // named for another platform (android, macos, linux, windows,
        // desktop) never reach the iOS binary; `desktop_*` stays counted
        // because desktop_update compiles into mobile. The generator rejects
        // globs that match nothing, so only the shapes present in the
        // tree today are listed; when a file in a new shape appears
        // (e.g. the first windows_* module), extend this list to keep it
        // in step with the regex.
        indoc::indoc! {"
                ios_native:
                  - 'apps/web/tauri/**'
                  - '!apps/web/tauri/**/android/**'
                  - '!apps/web/tauri/**/android_*'
                  - '!apps/web/tauri/**/android_*/**'
                  - '!apps/web/tauri/**/android.*'
                  - '!apps/web/tauri/**/*.android.*'
                  - '!apps/web/tauri/**/macos/**'
                  - '!apps/web/tauri/**/macos_*'
                  - '!apps/web/tauri/**/macos_*/**'
                  - '!apps/web/tauri/**/macos.*'
                  - '!apps/web/tauri/**/*.macos.*'
                  - '!apps/web/tauri/**/linux_*'
                  - '!apps/web/tauri/**/linux_*/**'
                  - '!apps/web/tauri/**/windows/**'
                  - '!apps/web/tauri/**/*.windows.*'
                  - '!apps/web/tauri/**/desktop/**'
                  - '!apps/web/tauri/**/desktop-*'
                  - '!apps/web/tauri/**/desktop-*/**'
                  - '!apps/web/tauri/**/desktop.*'
                  - '!apps/web/tauri/desktop-release.json'
                  - '!apps/web/tauri/.helix/**'
                  - '!apps/web/tauri/**/*.md'
            "},
    )
    .predicate_quantifier("every")
    .step()
    .id(NATIVE_FILTER.id())
}

/// Did this PR move the client cache wasm package version against its base?
/// Compared on the merge ref, so a bump that already landed on main does not
/// count. Fetches the base branch (shallow) for the comparison.
fn cache_wasm_version_bump() -> Step<Run> {
    Step::new("Detect a client cache wasm version bump")
        .run(indoc::indoc! {r#"
            set -euo pipefail
            manifest=crates/client/cache-wasm/Cargo.toml
            version() { git show "$1:$manifest" 2>/dev/null | sed -n 's/^version *= *"\([^"]*\)".*/\1/p' | head -1 | grep . || echo none; }
            # The merge commit's first parent is the main this merge result was
            # built on; a fresh fetch of main could be newer and misattribute
            # its bumps to the PR.
            base_sha=$(git cat-file -p HEAD | sed -n 's/^parent //p' | head -1)
            git fetch -q --depth=1 origin "$base_sha"
            echo "base_sha=${base_sha}" >> "$GITHUB_OUTPUT"
            base=$(version "$base_sha")
            head=$(version HEAD)
            echo "cache-wasm version: base ${base} (${base_sha:0:10}), merge result ${head}"
            if [[ "$base" != "$head" ]]; then
              echo "bumped=true" >> "$GITHUB_OUTPUT"
              echo "The client cache wasm version moved; the native app compiles that cache, so this counts as a native change."
            else
              echo "bumped=false" >> "$GITHUB_OUTPUT"
            fi
        "#})
        .id(CACHE_WASM.id())
        .shell("bash")
}

/// The PR's labels as they are now. `github.event.pull_request.labels` is
/// frozen at the event that started the run, so after the label workflow
/// re-runs this job it would still describe the old label set.
fn read_labels() -> Step<Run> {
    Step::new("Read the PR's current labels")
        .run(indoc::indoc! {r#"
            set -euo pipefail
            labels=$(gh pr view "$PR_NUMBER" --repo "$GH_REPO" --json labels --jq '[.labels[].name] | join(",")')
            echo "labels: ${labels:-<none>}"
            if [[ ",${labels}," == *",skip-ios-update,"* ]]; then
              echo "skip=true" >> "$GITHUB_OUTPUT"
            else
              echo "skip=false" >> "$GITHUB_OUTPUT"
            fi
        "#})
        .id(LABELS.id())
        .if_condition(native_changed())
        .shell("bash")
        .add_env(("GH_TOKEN", github().token()))
        .add_env(("GH_REPO", github().repository()))
        .add_env((
            "PR_NUMBER",
            github().event::<Str>("pull_request.number"),
        ))
}

fn setup_bun() -> Step<Use> {
    OvenShSetupBun::new("Setup Bun")
        .bun_version("1.3.13")
        .step()
        .id("bun")
        .if_condition(gated())
}

fn verify_bump() -> Step<Run> {
    Step::new("Verify iOS release numbers were bumped")
        .run("bun scripts/ios-verify-native-bump.mjs")
        .if_condition(gated())
        .id("bump")
        .working_directory(xtask_paths::repo_dir!("apps/web"))
        // The base the merge result was built on (fetched by the cache-wasm step).
        .add_env(("BASE_REF", CACHE_WASM.outputs.base_sha.read()))
}

/// Exports `APPLE_API_KEY` / `APPLE_API_ISSUER` via `GITHUB_ENV` and writes
/// the `.p8` where `ios-app-store.mjs` looks for it by default.
fn fetch_credentials() -> Step<Run> {
    Step::new("Fetch App Store Connect credentials from Doppler")
        .run(include_str!(
            "../scripts/ios_app_store_connect_credentials.sh"
        ))
        .shell("bash")
        .id("credentials")
        .if_condition(gated())
        .add_env(("DOPPLER_TOKEN", vars::IOS_ASC_READ_DOPPLER_TOKEN))
        .add_env(("DOPPLER_CONFIG", ASC_READ_CONFIG))
        .add_env(("DOPPLER_TOKEN_SECRET", SECRET))
}

/// Compares the approved build's stamp against the native tree of the PR's
/// *current* merge result — exactly what the floor derived from this build
/// claims ships. Asked through the API rather than taken from the checkout:
/// a re-run (the watcher's, the label workflow's, a human's) checks out the
/// merge commit as of the run's original event, which may predate native
/// code landing on main.
fn require_approved_version() -> Step<Run> {
    Step::new("Require Apple's approval of the App Store release")
        .run(concat!(
            include_str!("../scripts/ios_native_tree.sh"),
            include_str!("../scripts/pr_merge_commit.sh"),
            include_str!("../scripts/ios_native_check_live.sh")
        ))
        .if_condition(gated())
        .shell("bash")
        .id("live")
        .working_directory(xtask_paths::repo_dir!("apps/web"))
        .add_env(("GH_TOKEN", github().token()))
        .add_env(("GH_REPO", github().repository()))
        .add_env(("PR_NUMBER", github().event::<Str>("pull_request.number")))
}

fn skip_notice() -> Step<Run> {
    Step::new("Skipped via label")
        .run(
            "echo \"Native iOS changes detected, but the skip-ios-update label says they \
             don't break the native/web contract — skipping the App Store release gate.\"",
        )
        .if_condition(native_changed().and(LABELS.outputs.skip.read().is_set()))
}

/// Keep release instructions visible on the PR even when an earlier step fails.
fn pr_comment() -> Step<Use> {
    ActionsGithubScript::new(
        "Update iOS gate status on the PR",
        include_str!("../scripts/ios_native_check_comment.js"),
    )
    .step()
    .if_condition(
        (!cancelled()).and(
            github()
                .event::<Str>("pull_request.head.repo.full_name")
                .eq(github().repository()),
        ),
    )
    .add_env(("IOS_GATE_STEPS", to_json(whole_steps())))
}
