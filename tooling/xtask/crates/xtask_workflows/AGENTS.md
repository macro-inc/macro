# xtask_workflows

## What it is

`cargo x workflows`: every GitHub Actions workflow and composite action in
`.github/`, written in Rust on the vendored `../gh_workflow` model and rendered
to YAML, plus the files derived from them (`checks.lock`,
`.github/actionlint.yaml`, the typed bindings in `src/workflows/actions.rs`).

## Start here

- `src/workflows.rs`: the `WORKFLOWS` list, generate and `--check`.
- `src/workflows/steps.rs`, `vars.rs`, `runners.rs`: shared steps, secrets and
  vars, runner labels.
- `src/workflows/composite.rs`: our composite actions (`ACTIONS`).
- `src/actions.rs`: `actions.lock`, `actions fetch`, and the generator of
  `src/workflows/actions.rs` (`<Owner><Repo>`, `Local<Name>`, `Call<Name>`).

## Recipes

- Add a workflow: a module in `src/workflows/`, an entry in `WORKFLOWS`, then
  `cargo x workflows`.
- Add a third-party action: a line in `actions.lock`, then
  `cargo x workflows actions fetch` and `cargo x workflows`.
- Change an action's or reusable workflow's inputs: run `cargo x workflows`
  once before callers use the new setter (bindings come from the rendered files).

- `agent_runtime_rollout.rs` builds the static rollout CLI from the workflow
  commit and publishes an immutable bundle from the selected `main` commit on
  Namespace. The in-VPC migrator verifies the CLI's SHA-256 and submits one dev
  computer request using the image rollout's bucket and database credentials.
- `main_tests.rs` runs the test suites after pushes to `main`: it calls
  `web_app_tests.rs` and `cloud_storage_tests.rs`, which reuse the jobs of the
  PR checks `web_app_check_main.rs` and `code_check_cloud_storage.rs`, over
  the changes since `main` last passed (`scripts/main_tests_base.sh`).
- `main_guard.rs` runs when `Main Tests` turns red: `scripts/main_guard.ts`
  bisects the failed tests to a culprit (find job), takes an optional
  agent's patch (agent job) and leaves a tested revert or fix commit
  (propose job), and `scripts/main_guard_report.sh` checks and pushes it and
  opens its pull request. Its dry runs in throwaway repositories are
  `scripts/main_guard.test.ts`. Keep every secret out of the jobs that run
  the tests (the agent's key stays in the agent job, the write token in the
  report job, both as `main-guard` environment secrets), keep those jobs
  off PR-written and remote caches, and have the report job re-check
  everything it publishes against `main`'s history and the run's inputs.
  `PROTECTED`, `TEST_FILE` and `TEST_CODE` in `main_guard.ts` have
  hand-copied ERE twins in `main_guard_report.sh`; change both.
- `teammate_runtime_release.rs` publishes the teammate runtime release catalog
  from `main`, numbering patches itself; it embeds
  `scripts/agent_runtime_bundle.sh`, which the rollout shares, ahead of its
  own script. `check_teammate_runtime_version.rs` is the PR check on the
  template contract (major bumps only).

## Checks

- `cargo test -p xtask_workflows -p gh_workflow`
- `cargo x workflows --check`; `cargo x workflows diff --base <rev>` for a change
  meant to keep behaviour (prints `no semantic changes`).
- `nix develop .#workflow-lint -c sh -c 'actionlint && zizmor --offline .github'`

## Gotchas

- Never edit `src/workflows/actions.rs` or anything under `.github/` it
  generates; `--check` fails.
- Long shell scripts go in `.sh` files via `include_str!`: rustfmt re-indents
  `\`-continued lines inside string literals on every run.
- `checks.lock` diffs are check renames GitHub or our gate scripts will notice.
- Give a new release or deploy job a `runners::JobPriority` (or
  `with_environment_priority` when it reads an `environment` input) and add
  its file to `PRIORITIZED` in `src/workflows/test.rs`; never prioritize
  anything a pull request runs, or deploys queue behind PR CI again.

## Related

- Rules: `.agents/rules/infra/github-workflows.md`
