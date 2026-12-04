---
pr: 8177
title: "fix(build): retain embedded Deno assets in deployment sources"
date: 2026-10-16
area: "build"
crates: []
paths:
  - ".github/workflows/code_check_cloud_storage.yml"
  - "docs/development/infrastructure.md"
  - "nix/cloud-storage.nix"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage.rs"
severity: user-facing
source: backfilled
---

# fix(build): retain embedded Deno assets in deployment sources

[#8177](https://github.com/macro-inc/macro/pull/8177), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

Dev deployment after #7841 fails because Nix removes the `.mjs` files embedded by `code_execution`. Cargo tests use the full checkout and did not catch the deployment source filter. [Failed agent-harness build](https://github.com/macro-inc/macro/actions/runs/38954774998/job/117157139030).

## Fix

- Retain `.mjs` assets in the shared Nix source filter, including per-service deployment sources.
- Add a Nix check that verifies the bootstrap, SDK and Handlebars bundles are nonempty in both the filtered workspace and the actual pruned agent-harness deployment source.
- Run that check in Rust CI before formatting/clippy, and document the build-asset requirement.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
