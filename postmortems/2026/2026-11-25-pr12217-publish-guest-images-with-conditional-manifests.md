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
source: backfilled
---

# fix(firecracker): publish guest images with conditional manifests

[#12217](https://github.com/macro-inc/macro/pull/12217), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

The rollout's S3 credentials cannot list the bucket. S3 can return 403 for a missing manifest, so checking for a definitive 404 prevented the workflow from publishing its first image.

## Fix

- Upload the compressed image files to keys named by the SHA-256 of their uncompressed contents.
- Create the manifest conditionally after the files upload. On a precondition failure, compare the existing manifest against the build before proceeding.
- Presign the digest-based object keys and surface S3 errors in the build log.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
