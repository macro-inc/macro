---
pr: 13179
title: "fix(ci): validate an image rollout without fetching every branch"
date: 2026-12-03
area: "ci"
crates: []
paths:
  - ".github/workflows/firecracker-image-rollout.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/firecracker_image_rollout_validate.sh"
severity: ci
source: enriched
---

# fix(ci): validate an image rollout without fetching every branch

[#13179](https://github.com/macro-inc/macro/pull/13179), merged 2026-12-03.

## Symptom

The Firecracker rollout validation job timed out during checkout, blocking the development image build.

## Root cause

`firecracker_image_rollout.rs` requested a full checkout of every branch's history even though validation only needed ancestry on `main`.

## Fix

The workflow checks out one commit. `firecracker_image_rollout_validate.sh` fetches `main` with `--filter=tree:0` and unshallows only when needed.

## How it was found

The validation job hit its ten-minute timeout inside checkout twice.

## Prevention

No new regression test added.

## Prior art

None found.
