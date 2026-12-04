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
source: backfilled
---

# fix(firecracker): build rollout CLI before the migrator job

[#12240](https://github.com/macro-inc/macro/pull/12240), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

The image rollout job on the database migrator lost its runner before recording an upgrade. The same step compiled the release CLI from source before accessing the database. The image build runner can prepare that binary while the migrator is still free to handle database jobs.

## Fix

- Build and smoke-run a static `image-upgrade` binary from the workflow commit before publishing the image.
- Upload the binary and pass its checksum independently through the build job output. Verify it on the migrator before opening any database connection.
- Drop the image bucket credentials from both CLI invocations and keep image presigning and the dev database lookup on their existing path.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
