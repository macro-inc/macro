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
source: enriched
---

# fix(ci): build the agent runtime rollout CLI on Namespace

[#12353](https://github.com/macro-inc/macro/pull/12353), merged 2026-11-29.

## Symptom

The runtime rollout build exhausted the database migration runner's memory and left deployment migrations queued.

## Root cause

The in-VPC rollout job compiled the release CLI on the small `db-migrator` runner.

## Fix

`agent-runtime-rollout.yml` builds the static CLI on Namespace with the shared `build_rollout_cli.sh`, publishes it, and exposes its checksum. The in-VPC job consumes the built artifact.

## How it was found

The rollout job ran out of memory and the runner stopped responding.

## Prevention

`xtask_workflows/src/workflows/test.rs` checks the generated rollout workflow.

## Prior art

- [#12240](https://github.com/macro-inc/macro/pull/12240): Moved the Firecracker image rollout CLI build ahead of the migrator job.
