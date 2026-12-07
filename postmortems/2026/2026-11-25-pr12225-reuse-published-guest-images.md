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
source: enriched
---

# fix(firecracker): reuse published guest images

[#12225](https://github.com/macro-inc/macro/pull/12225), merged 2026-11-25.

## Symptom

The guest image rollout stopped before uploads when compression hit a symlink. Cold builds of the same commit also produced different artifact digests.

## Root cause

The rollout called zstd on output paths that were symlinks, and the manifest did not identify the commit for reuse.

## Fix

The build script streams file contents to zstd and reports failures by file. The rollout records the source commit in the manifest and reuses validated published digests for a repeat build.

## How it was found

_not recorded_

## Prevention

`xtask_workflows/src/workflows/firecracker_image_rollout/test.rs` exercises the publication and reuse behavior.

## Prior art

- [#12217](https://github.com/macro-inc/macro/pull/12217): Introduced the conditional guest-image manifest.
