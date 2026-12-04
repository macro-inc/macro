---
pr: 5810
title: "fix(local): trigger local-stack-binaries cache push on nix-support changes"
date: 2026-08-21
area: "local"
crates: []
paths:
  - ".github/workflows/push_local_stack_binaries.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/push_local_stack_binaries.rs"
severity: ci
source: backfilled
---

# fix(local): trigger local-stack-binaries cache push on nix-support changes

[#5810](https://github.com/macro-inc/macro/pull/5810), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Pinning a crate output hash in `nix-support/root-cargo-output-hashes.nix` changes the `local-stack-binaries` derivation.
- The `Push local stack binaries` workflow's path filter did not include `nix-support/**`, so the hash pin in #5807 never republished the new closure.
- Cloud install then compiled the five local-only binaries from source (~10 min) instead of substituting them from S3. Adding `nix-support/**` matches `deploy_on_push`.

## How it was found

_not recorded_

## Prevention

- [ ] After merge, confirm the workflow runs on `main` (this YAML change itself is already in the existing path filter)
- [ ] Confirm the run pushes `.#local-stack-binaries` to the S3 cache
- [ ] Next Cloud environment bake should substitute the local-only packages instead of building them

## Prior art

_not recorded_
