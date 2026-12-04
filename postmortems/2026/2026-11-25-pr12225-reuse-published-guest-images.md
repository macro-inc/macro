---
pr: 12225
title: "fix(firecracker): reuse published guest images"
date: 2026-11-25
area: "firecracker"
crates: []
paths:
  - ".github/workflows/firecracker-image-rollout.yml"
  - "docs/runbooks/firecracker-computers-rollout.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/firecracker_image_rollout_build.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/firecracker_image_rollout_run.sh"
severity: internal
source: backfilled
---

# fix(firecracker): reuse published guest images

[#12225](https://github.com/macro-inc/macro/pull/12225), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

The image build exposes the kernel and system disk as symlinks. zstd skipped the first symlink and exited with status 1. Quiet mode hid the warning, so the rollout stopped after hashing the files and before uploading them.

Separate cold builds of the same commit produced different digests. Subsequent rollouts need the files from the first successful publish.

## Fix

- Stream the image contents into zstd and report compression failures by file.
- Store the source commit with the file manifest. Reuse its validated digest list for later rollouts of the same commit.
- Keep the conditional manifest write and equality check when two publishes race.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
