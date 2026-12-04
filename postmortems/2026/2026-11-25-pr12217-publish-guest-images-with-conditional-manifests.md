---
pr: 12217
title: "fix(firecracker): publish guest images with conditional manifests"
date: 2026-11-25
area: "firecracker"
crates: []
paths:
  - ".github/workflows/firecracker-image-rollout.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/firecracker_image_rollout_build.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/firecracker_image_rollout_run.sh"
severity: ci
source: enriched
---

# fix(firecracker): publish guest images with conditional manifests

[#12217](https://github.com/macro-inc/macro/pull/12217), merged 2026-11-25.

## Symptom

The image rollout workflow could fail to publish its first guest image.

## Root cause

It required a definitive missing-manifest response, but the restricted S3 credentials could receive 403 for a missing object.

## Fix

The rollout uses digest-based object keys and creates the manifest conditionally after upload. On a precondition failure it checks the existing manifest against the build before proceeding.

## How it was found

_not recorded_

## Prevention

The Firecracker image rollout workflow generator's `test.rs` under `tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout/` adds publication coverage.

## Prior art

None found.
