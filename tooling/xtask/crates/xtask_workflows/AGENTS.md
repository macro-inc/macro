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

- `agent_runtime_rollout.rs` builds a static `teammates_admin` from the
  workflow commit and publishes an immutable bundle from the selected `main`
  commit on Namespace. The roll-out job verifies the CLI's SHA-256, presigns
  the bundle with the image rollout's bucket credentials, and runs
  `teammates_admin runtime update --wait` against dev's agent_harness_service
  with its `INTERNAL_API_KEY` (from Doppler via `DOPPLER_TOKEN`); it has no
  database access. `scripts/build_rollout_cli.sh` builds `CLI_BIN` of
  `CLI_PACKAGE` (with `CLI_FEATURE` when set, and without default features
  when `CLI_DEFAULT_FEATURES=false`), as the image rollout does.
- `firecracker_image_rollout.rs` builds an image and makes it both families'
  desired one through `teammates_admin images` (publish, wait-staged,
  set-desired) in the `teammates-<env>` GitHub environment, with only its
  `TEAMMATES_OPERATOR_KEY`; dispatched for dev or prod, and on weekdays for dev.
- `main_tests.rs` runs the test suites after pushes to `main`: it calls
  `web_app_tests.rs` and `cloud_storage_tests.rs`, which reuse the jobs of the
  PR checks `web_app_check_main.rs` and `code_check_cloud_storage.rs`, over
  the changes since `main` last passed (`scripts/main_tests_base.sh`).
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
