---
description: "GitHub Actions workflows are written in Rust with the xtask_workflows generator, never as hand-written YAML."
paths:
  - ".github/workflows/**"
  - "tooling/xtask/crates/xtask_workflows/**"
globs: ".github/workflows/**,tooling/xtask/crates/xtask_workflows/**"
alwaysApply: false
---


# Write workflows in Rust with `cargo x workflows`

Workflow YAML is generated from Rust so jobs share typed runners, secrets, and
steps; hand-edited YAML drifts and fails CI's `cargo x workflows --check`.

- A new workflow is a module in `tooling/xtask/crates/xtask_workflows/src/workflows/`
  registered in `WORKFLOWS` (`workflows.rs`). Reuse `runners`, `vars`, and
  `steps` instead of inlining labels, env, or step definitions.
- The workflow model is our vendored `tooling/xtask/crates/gh_workflow`; extend
  it there when it can't express something, never patch rendered YAML.
- Build expressions with `gh_workflow::expr::typed` (`github()`, `needs()`,
  `steps()`, `input()`, ...). Rendering rejects any expression that reads a
  context its key doesn't offer (e.g. `secrets` in a step `if:`).
- Never put an expression inside a `run` script or `actions/github-script`
  `script`: GitHub pastes it in as code. Set it in the step's `env` and read
  `"$NAME"` or `process.env.NAME`; rendering rejects `${{` there.
- Give each job and step that anything refers to a `JobHandle` / `StepHandle`
  const next to its definition, with outputs as `JobOutput<T>` / `StepOutput<T>`
  fields (`Flag` for `'true'`/`'false'`). Use the handle for `add_job`, `needs`,
  `.id(..)`, and declaring and reading outputs, so a wrong name fails to compile.
  Rendering still fails on reading an unlisted `needs.X`, an undeclared output,
  or a step that hasn't run yet.
- Composite actions are modules in `workflows/composite/`, registered in
  `composite::ACTIONS`. Call one through its generated `Local<Name>` type, and a
  reusable workflow through its `Call<Name>` type (`src/workflows/actions.rs`).
- Change a generated workflow (header `DO NOT EDIT`) in its source module, run
  `cargo x workflows`, and commit the regenerated YAML with it.
- `cargo x workflows` also writes `xtask_workflows/checks.lock`: every check
  name, the required statuses (`CI gate`, `cla`), and the job names scripts
  read. A diff there is a rename GitHub or a script will notice; keep the
  required ones byte-identical.
- A formatting-only change (emitter, key order, expression spelling) must print
  `no semantic changes` from `cargo x workflows diff --base <rev>`.
- New CI scripts are Rust or TypeScript, never Python. A step with no checkout
  embeds its script with `include_str!` and runs it on the hosted image's Node.
- Pin each third-party action to one SHA (CS-39) in `xtask_workflows/actions.lock`,
  run `cargo x workflows actions fetch` and `cargo x workflows`, and use it
  through its generated type in `src/workflows/actions.rs`, never `Step::uses`.
- `check generated workflows` runs actionlint (shellcheck on `run` scripts) and
  zizmor. Fix a finding when the fix leaves what the job runs unchanged;
  otherwise allowlist it with its reason, one rule and file per entry:
  shellcheck in `SHELLCHECK_IGNORES` (`src/workflows/actionlint.rs`, which
  generates `.github/actionlint.yaml`), a zizmor finding on one step with
  `Step::zizmor_ignore`, any other in `.github/zizmor.yml`. New runner labels
  go in `runners.rs`.

Check: `cargo x workflows --check` passes, every `.github/workflows/*.yml` has
the generated header, `nix develop .#workflow-lint -c sh -c 'actionlint &&
zizmor --offline .github'` passes, and the `rust-workflows-*` ast-grep rules
report nothing.
