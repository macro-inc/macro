---
pr: 12240
title: "fix(firecracker): build rollout CLI before the migrator job"
date: 2026-11-25
area: "firecracker"
crates: []
paths:
  - ".github/workflows/firecracker-image-rollout.yml"
  - "docs/runbooks/firecracker-computers-rollout.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/firecracker_image_rollout_cli.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/firecracker_image_rollout_run.sh"
severity: internal
source: enriched
---

# fix(firecracker): build rollout CLI before the migrator job

[#12240](https://github.com/macro-inc/macro/pull/12240), merged 2026-11-25.

## Symptom

The database migrator runner was lost before the image rollout job recorded an upgrade.

## Root cause

The migrator job compiled the rollout CLI before accessing the database.

## Fix

Build and smoke-run a static CLI in the build job and transfer it as an artifact. Verify the independently supplied digest before the migrator opens a connection.

## How it was found

The rollout job lost its runner before writing the upgrade.

## Prevention

`tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout/test.rs` covers digest rejection at the migrator.

## Prior art

None found.
