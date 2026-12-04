---
pr: 12353
title: "fix(ci): build the agent runtime rollout CLI on Namespace"
date: 2026-11-29
area: "ci"
crates: []
paths:
  - ".github/workflows/agent-runtime-rollout.yml"
  - ".github/workflows/firecracker-image-rollout.yml"
  - "docs/runbooks/firecracker-computers-rollout.md"
  - "tooling/xtask/crates/xtask_workflows/AGENTS.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/agent_runtime_rollout.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/runners.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/agent_runtime_rollout_run.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/build_rollout_cli.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/test.rs"
severity: ci
source: backfilled
---

# fix(ci): build the agent runtime rollout CLI on Namespace

[#12353](https://github.com/macro-inc/macro/pull/12353), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

The agent runtime rollout's roll-out job compiled `agent-runtime-update` with
`cargo build --release` on the in-VPC `db-migrator` runner. On 2026-11-25
that build ran the 1 GiB runner out of memory; it stopped answering, and every
deploy's database migration queued behind it for two days. That runner is
being rebuilt without a Rust toolchain, so this job has to get the binary from
somewhere else.

## Fix

- The build job, on Namespace, builds the static CLI from the workflow's
  commit with the script the Firecracker image rollout already uses (renamed
  `build_rollout_cli.sh`, now taking the binary and feature), uploads it as an
  artifact, and exposes its SHA-256 as a job output. It then checks out the
  bundle commit (`source_sha`, `clean: false`) and builds the bundle as
  before. Its timeout goes from 45 to 120 minutes, since it compiles the CLI
  too.
- The roll-out job, on `db-migrator`, no longer checks out or compiles
  anything: it downloads the CLI, checks the digest against the build job's
  output, and runs it.
- `workflows/test.rs` fails when a run step of a job on the `db-migrator`
  label calls `cargo`, `rustup` or `nix`. It fails on main, naming the roll-out
  step. It reads the step's inline text only, so a build started from a
  script the step calls is not caught.
- The Firecracker rollout runbook and the `xtask_workflows` guide describe
  the handoff.

Reviewed in 1 round with GPT-6.2-Sol.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
