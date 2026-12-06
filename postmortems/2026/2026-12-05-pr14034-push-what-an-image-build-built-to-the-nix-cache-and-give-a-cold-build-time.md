---
pr: 14034
title: "fix(ci): push what an image build built to the nix cache, and give a cold build time"
date: 2026-12-05
area: "ci"
crates:
  - "xtask_workflows"
paths:
  - ".github/workflows/firecracker-image-rollout.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/firecracker_image_cache_push.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/firecracker_image_store_snapshot.sh"
  - "docs/runbooks/firecracker-computers-rollout.md"
  - "postmortems/2026/2026-12-05-pr14034-push-what-an-image-build-built-to-the-nix-cache-and-give-a-cold-build-time.md"
severity: ci
source: written
---

# fix(ci): push what an image build built to the nix cache, and give a cold build time

[#14034](https://github.com/macro-inc/macro/pull/14034), merged 2026-12-05.

## Symptom

A dev image build was cancelled at the build job's 120-minute limit, after
building 852 derivations from source, and its rollout never ran.

## Root cause

The build job relies on its runner's `/nix` cache volume. A cold volume means
building the guest closure from source (herdr and its Zig dependencies,
gettext, the teammate runtime). That takes longer than the limit allowed. A
cancelled job doesn't commit its volume, and the job pushed nothing to the
binary cache, so a retry started just as cold.

## Fix

The job snapshots the store before the build. Afterwards, even after a failure
or cancel, it pushes the paths it built itself (not the image output) to the
signed binary cache. The limit is now five hours.

## How it was found

The rollout's build job ended `cancelled`. Its log showed the derivations it
was building when the limit hit.

## Prevention

Workflow tests cover the push's selection of paths and its `always()` step.
Each build now leaves the cache warmer for the next.

## Prior art

None found.
