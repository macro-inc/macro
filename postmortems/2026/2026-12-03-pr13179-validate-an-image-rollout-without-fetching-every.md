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
source: backfilled
---

# fix(ci): validate an image rollout without fetching every branch

[#13179](https://github.com/macro-inc/macro/pull/13179), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The Firecracker image rollout's validate job checked out the full history of every branch (about 3000). It hit its 10-minute timeout inside `actions/checkout` twice in a row, so the dev image couldn't be built.

## Fix

- The validate job checks out one commit.
- Its script fetches main's whole history as commits only (`--filter=tree:0`, unshallowing a shallow checkout). That is all its three ancestry checks read. From scratch it takes about 16 s.
- Regenerated with `cargo x workflows`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
