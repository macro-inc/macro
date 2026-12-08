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
source: enriched
---

# fix(local): trigger local-stack-binaries cache push on nix-support changes

[#5810](https://github.com/macro-inc/macro/pull/5810), merged 2026-08-21.

## Symptom

Cloud environment installs compiled local stack binaries from source after a crate output hash changed.

## Root cause

The workflow path filter omitted `nix-support/**`, so a hash pin changed the local binaries derivation without triggering a cache publish.

## Fix

Add `nix-support/**` to the workflow and its definition in `tooling/xtask/crates/xtask_workflows/src/workflows/push_local_stack_binaries.rs`. Hash changes now trigger cache publication.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5807](https://github.com/macro-inc/macro/pull/5807): Pinned the crate output hash that changed the derivation without triggering the workflow.
