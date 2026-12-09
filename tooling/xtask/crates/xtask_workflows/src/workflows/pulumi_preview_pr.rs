//! `Pulumi Preview on PR` — detects which cloud-storage services a PR touches
//! and fans out a pulumi preview per service via `reusable_preview_service`.
//! Generated into `pulumi_preview_pr.yml` (replaces the hand-written
//! `pulumi-preview-pr.yml`).
//!
//! It runs only when someone adds the [`RUN_LABEL`] label, never on a push:
//! every push to `main` deploys dev, which applies the same stacks, so a
//! preview is a dry run to ask for before merging a risky stack change. The
//! detect job removes the label, so adding it again previews again. Runs for
//! any other label, and re-runs, skip every job or take a concurrency group of
//! their own, so they never cancel a newer requested preview (as in `pr_ci`).
//! A fork's PR gets no preview: its run has neither the deploy credentials nor
//! a token that can remove the label, so a maintainer removes it by hand.

use gh_workflow::expr::typed::{
    Bool, Expr, Flag, JobHandle, JobOutput, Json, Num, StepHandle, StepOutput, Str, always,
    from_json, github, matrix,
};
use gh_workflow::{
    CallJob, Concurrency, Event, Job, Level, Permissions, PullRequest, PullRequestType, Run, Step,
    Strategy, Use, Workflow, ZizmorRule,
};

use xtask_paths::RepoGlob;

use crate::workflows::actions::{ActionsCheckout, CallReusablePreviewService, DornyPathsFilter};
use crate::workflows::runners;

#[cfg(test)]
mod test;

pub(crate) struct DetectChangesOutputs {
    /// The affected services, as a JSON array.
    pub services: JobOutput<Str>,
    /// Whether any service is affected.
    pub has_changes: JobOutput<Flag>,
}

/// The job that finds the services a PR affects.
pub(crate) const DETECT_CHANGES: JobHandle<DetectChangesOutputs> = JobHandle::new(
    "detect-changes",
    DetectChangesOutputs {
        services: JobOutput::new("detect-changes", "services"),
        has_changes: JobOutput::new("detect-changes", "has-changes"),
    },
);

pub(crate) struct DetectOutputs {
    /// The affected services, as a JSON array.
    pub services: StepOutput<Str>,
    /// Whether any service is affected.
    pub has_changes: StepOutput<Flag>,
}

/// The step that writes [`DETECT_CHANGES`]'s outputs.
pub(crate) const DETECT: StepHandle<DetectOutputs> = StepHandle::new(
    "detect",
    DetectOutputs {
        services: StepOutput::new("detect", "services"),
        has_changes: StepOutput::new("detect", "has-changes"),
    },
);

struct ChangedFilesOutputs {
    files: StepOutput<Str>,
}

const CHANGED_FILES: StepHandle<ChangedFilesOutputs> = StepHandle::new(
    "changed-files",
    ChangedFilesOutputs {
        files: StepOutput::new("changed-files", "preview_files"),
    },
);

pub(crate) const PREVIEW_SERVICES: JobHandle<()> = JobHandle::new("preview-services", ());

/// Adding this label to a PR previews the stacks it changes.
pub const RUN_LABEL: &str = "pulumi-preview";

/// The most previews that run at once. A change to shared infra code previews
/// all 34 services; at once they held 272 vCPU of the shared runner pool.
const MAX_PARALLEL: u32 = 8;

/// Inputs that can change a stack's definition. Crate and service code is left
/// out on purpose: its preview is always the same "Lambda code / image changed"
/// diff, and producing it costs a from-scratch Lambda build per stack. So are
/// the Nix setup actions: every job sets up Nix with them, so a change to them
/// fails a deploy or any other job, and says nothing about a stack.
const TRIGGER_PATHS: &[RepoGlob<'static>] = &[
    RepoGlob::new("infra/**"),
    // `infra/stacks/kafka-cluster` reads its topics from this generated file.
    RepoGlob::new(".github/kafka-cluster-topics.json"),
    RepoGlob::new(".github/services-config.json"),
    RepoGlob::new(".github/workflows/pulumi_preview_pr.yml"),
    RepoGlob::new(".github/workflows/reusable_preview_service.yml"),
    RepoGlob::new(".github/actions/preview-cloud-storage-pulumi/**"),
    RepoGlob::new(".github/scripts/build-cloud-storage-lambdas-nix.sh"),
];

/// The label was added to a PR from a branch of this repository.
fn requested() -> Expr<Bool> {
    github().event::<Str>("label.name").eq(RUN_LABEL).and(
        github()
            .event::<Str>("pull_request.head.repo.full_name")
            .eq(github().repository()),
    )
}

/// Build the workflow.
pub fn pulumi_preview_pr() -> Workflow {
    Workflow::new("Pulumi Preview on PR")
        .on(Event::default().pull_request(
            PullRequest::default()
                .add_branch("main")
                .add_type(PullRequestType::Labeled),
        ))
        .concurrency(
            // One group per PR for requests, so a newer request cancels the
            // older preview; a group per run for every other label and for a
            // re-run, which must not cancel a newer request.
            Concurrency::new(format!(
                "{}-{}-{}",
                github().workflow(),
                github().event::<Num>("pull_request.number"),
                requested()
                    .and(github().run_attempt().eq("1"))
                    .then_else("requested", github().run_id())
            ))
            .cancel_in_progress(true),
        )
        .permissions(
            Permissions::default()
                .contents(Level::Read)
                .pull_requests(Level::Write)
                .id_token(Level::Write),
        )
        .add_job(DETECT_CHANGES, detect_changes())
        .add_job(PREVIEW_SERVICES, preview_services())
        .add_job("preview-status", preview_status())
}

fn detect_changes() -> Job {
    Job::default()
        .name("Detect Changed Services")
        .cond(requested())
        .timeout_minutes(10u32)
        .runs_on(runners::Runner::Small.to_string())
        .permissions(
            Permissions::default()
                .contents(Level::Read)
                .issues(Level::Write)
                .pull_requests(Level::Write),
        )
        .add_output(
            DETECT_CHANGES.outputs.services.name(),
            DETECT.outputs.services.read(),
        )
        .add_output(
            DETECT_CHANGES.outputs.has_changes.name(),
            DETECT.outputs.has_changes.read(),
        )
        .add_step(take_the_request())
        .add_step(checkout())
        .add_step(changed_files())
        .add_step(read_rename_sources())
        .add_step(base_services_config())
        .add_step(detect_affected_services())
}

/// Remove the label, so adding it again previews again. A re-run's first
/// attempt already did, and the label on the PR now is a newer request.
fn take_the_request() -> Step<Run> {
    Step::new("Take the request")
        .run(indoc::indoc! {r#"
            gh api -X DELETE "repos/$GITHUB_REPOSITORY/issues/$PR_NUMBER/labels/$RUN_LABEL" > /dev/null \
              || echo "::warning::Could not remove the $RUN_LABEL label"
        "#})
        .add_env(("GH_TOKEN", github().token()))
        .add_env(("PR_NUMBER", github().event::<Num>("pull_request.number")))
        .add_env(("RUN_LABEL", RUN_LABEL))
        .if_condition(github().run_attempt().eq("1"))
}

/// `.github/services-config.json` as the base branch has it, so a change to
/// one service's entry previews that service alone. The checkout is the PR's
/// merge commit, whose first parent is the base this merge was built on.
fn base_services_config() -> Step<Run> {
    Step::new("Read the base services config").run(indoc::indoc! {r#"
        if git show HEAD^1:.github/services-config.json > "$RUNNER_TEMP/base-services-config.json"; then
          echo "Read the services config from the merge commit's first parent"
        else
          rm -f "$RUNNER_TEMP/base-services-config.json"
          echo "::notice::No base services config; a change to it previews every service"
        fi
    "#})
}

fn preview_services() -> CallJob {
    CallReusablePreviewService::new("dev", matrix::<Str>("service"))
        .github_token(github().token())
        .inherit_secrets()
        .job()
        .name(format!("Preview {}", matrix::<Str>("service")))
        .needs(vec![DETECT_CHANGES.to_string()])
        .cond(DETECT_CHANGES.outputs.has_changes.read().is_set())
        .strategy(Strategy {
            fail_fast: Some(false),
            matrix: Some(serde_json::json!({
                "service": serde_json::Value::from(from_json::<Json>(
                    DETECT_CHANGES.outputs.services.read()
                )),
            })),
            max_parallel: Some(MAX_PARALLEL),
        })
}

fn preview_status() -> Job {
    Job::default()
        .name("Preview Status")
        .needs(vec![
            DETECT_CHANGES.to_string(),
            PREVIEW_SERVICES.to_string(),
        ])
        .cond(always().and(requested()))
        .timeout_minutes(5u32)
        .runs_on(runners::Runner::Small.to_string())
        .add_step(summary())
}

fn checkout() -> Step<Use> {
    ActionsCheckout::new("Checkout Repo")
        .fetch_depth(2)
        .step()
        .zizmor_ignore(
            ZizmorRule::Artipacked,
            "Path detection may fetch the PR base commit",
        )
}

fn changed_files() -> Step<Use> {
    let globs: String = TRIGGER_PATHS
        .iter()
        .map(|path| format!("  - '{}'\n", path.as_str()))
        .collect();

    // Compare the checked-out merge commit to the event's base SHA so a
    // rerun still filters the original changes after the PR has moved on.
    DornyPathsFilter::new("Get changed files", format!("preview:\n{globs}"))
        .token("")
        .list_files("json")
        .step()
        .id(CHANGED_FILES.id())
}

/// The path filter reports both sides of a rename. Keep only the destination,
/// as with the previous action, while retaining standalone deletions.
fn read_rename_sources() -> Step<Run> {
    Step::new("Read renamed paths")
        .run(indoc::indoc! {r#"
            git diff --find-renames --name-status --diff-filter=R -z "$PR_BASE" HEAD |
              jq -Rs 'split("\u0000") | [range(1; length; 3) as $i | .[$i]]' > "$RUNNER_TEMP/rename-sources.json"
        "#})
        .shell("bash")
        .add_env(("PR_BASE", github().event::<Str>("pull_request.base.sha")))
}

fn detect_affected_services() -> Step<Run> {
    Step::new("Detect affected services")
        .run(indoc::indoc! {r#"
            services=()

            # Markdown changes no stack, so a README edit previews nothing.
            changed_files="$RUNNER_TEMP/changed-files.txt"
            jq -nr --argjson files "$CHANGED_FILES" --slurpfile renamed "$RUNNER_TEMP/rename-sources.json" \
              '($files - $renamed[0])[] | select(endswith(".md") | not)' > "$changed_files"

            config=$(cat .github/services-config.json)

            # Shared infra code, root infra manifests, and the preview's own
            # machinery can change every stack.
            preview_all=false
            while IFS= read -r file; do
              if [[ "$file" == infra/packages/* || \
                    ( "$file" == infra/* && "${file#infra/}" != */* ) || \
                    "$file" == ".github/workflows/pulumi_preview_pr.yml" || \
                    "$file" == ".github/workflows/reusable_preview_service.yml" || \
                    "$file" == .github/actions/preview-cloud-storage-pulumi/* || \
                    "$file" == ".github/scripts/build-cloud-storage-lambdas-nix.sh" ]]; then
                preview_all=true
                break
              fi
            done < "$changed_files"

            # A change to the services config previews the services whose entry
            # changed, or every service when anything outside `.services` changed
            # or the base config can't be read.
            base_config="$RUNNER_TEMP/base-services-config.json"
            config_changed=false
            if grep -qxF .github/services-config.json "$changed_files"; then
              if [[ -f "$base_config" ]] && \
                  [[ "$(jq -cS 'del(.services)' "$base_config")" == "$(jq -cS 'del(.services)' <<< "$config")" ]]; then
                config_changed=true
              else
                preview_all=true
              fi
            fi

            # An assignment fails the script when jq cannot parse the config; a
            # `for` over the substitution would loop over nothing and pass.
            service_names=$(jq -r '.services | keys[]' <<< "$config")
            for service in $service_names; do
              bootstrap_pending=$(jq -r --arg s "$service" '.services[$s].bootstrap_pending // empty' <<< "$config")
              if jq -e --arg s "$service" '.services[$s].bootstrap_pending != null' <<< "$config" > /dev/null; then
                echo "::notice::Deferring $service live infrastructure checks: $bootstrap_pending"
                continue
              fi
              service_changed=$preview_all

              stack_path=$(jq -r --arg s "$service" '.services[$s].stack_path // empty' <<< "$config")
              if [[ "$service_changed" != "true" && -n "$stack_path" ]]; then
                while IFS= read -r file; do
                  if [[ "$file" == $stack_path ]]; then
                    service_changed=true
                    break
                  fi
                done < "$changed_files"
              fi

              if [[ "$service_changed" != "true" && "$config_changed" == "true" ]] && \
                  [[ "$(jq -cS --arg s "$service" '.services[$s]' "$base_config")" != \
                     "$(jq -cS --arg s "$service" '.services[$s]' <<< "$config")" ]]; then
                service_changed=true
              fi

              # The kafka-cluster stack reads its topics from this generated file.
              if [[ "$service" == "kafka-cluster" ]] && \
                  grep -qxF .github/kafka-cluster-topics.json "$changed_files"; then
                service_changed=true
              fi

              if [[ "$service_changed" == "true" ]]; then
                services+=("$service")
              fi
            done

            # A stack directory no service's `stack_path` claims gets no preview.
            unmapped=$(sed -n 's|^infra/stacks/\([^/]*\)/.*|\1|p' "$changed_files" | sort -u |
              while IFS= read -r stack; do
                if ! jq -e --arg p "infra/stacks/$stack/**" \
                  'any(.services[]; .stack_path == $p)' <<< "$config" > /dev/null; then
                  echo "$stack"
                fi
              done)
            if [[ -n "$unmapped" ]]; then
              echo "::warning::No preview for infra/stacks/{$(paste -sd, <<< "$unmapped")}: no service in .github/services-config.json has that stack_path"
            fi

            if [ ${#services[@]} -eq 0 ]; then
              echo "has-changes=false" >> "$GITHUB_OUTPUT"
              echo "services=[]" >> "$GITHUB_OUTPUT"
              echo "No services affected by changes"
            else
              echo "has-changes=true" >> "$GITHUB_OUTPUT"
              services_json=$(printf '%s\n' "${services[@]}" | jq -R . | jq -s -c .)
              echo "services=${services_json}" >> "$GITHUB_OUTPUT"
              echo "Services to preview: ${services[*]}"
            fi
        "#})
        .add_env(("CHANGED_FILES", CHANGED_FILES.outputs.files.read()))
        .id(DETECT.id())
}

fn summary() -> Step<Run> {
    Step::new("Summary")
        .run(indoc::indoc! {r#"
            if [[ "$DETECT_RESULT" != "success" ]]; then
              echo "❌ Detecting the changed services failed"
              exit 1
            elif [[ "$HAS_CHANGES" == "false" ]]; then
              echo "ℹ️ No services were affected by the changes in this PR"
            elif [[ "$PREVIEW_SERVICES_RESULT" == "failure" ]]; then
              echo "❌ One or more Pulumi previews failed"
              exit 1
            elif [[ "$PREVIEW_SERVICES_RESULT" == "success" ]]; then
              echo "✅ All Pulumi previews completed successfully"
            elif [[ "$PREVIEW_SERVICES_RESULT" == "skipped" ]]; then
              echo "ℹ️ No services were affected by the changes in this PR"
            fi
        "#})
        .add_env(("DETECT_RESULT", DETECT_CHANGES.result()))
        .add_env(("HAS_CHANGES", DETECT_CHANGES.outputs.has_changes.read()))
        .add_env(("PREVIEW_SERVICES_RESULT", PREVIEW_SERVICES.result()))
}
