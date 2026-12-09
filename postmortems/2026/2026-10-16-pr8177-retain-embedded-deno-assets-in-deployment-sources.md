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
source: enriched
---

# fix(build): retain embedded Deno assets in deployment sources

[#8177](https://github.com/macro-inc/macro/pull/8177), merged 2026-10-16.

## Symptom

A development deployment failed when compiling the agent harness because embedded Deno JavaScript assets were missing.

## Root cause

The Nix asset filter in `nix/cloud-storage.nix` excluded `.mjs` assets embedded by `code_execution`. Cargo tests used the unfiltered checkout.

## Fix

The Nix filter retains `.mjs` assets in workspace and per-service sources. Rust CI checks that the Deno bootstrap, SDK, and Handlebars bundles are present and nonempty in both inputs.

## How it was found

The agent harness deployment build exposed the missing files after #7841.

## Prevention

`nix/cloud-storage.nix` adds the `code-execution-assets` check and `.github/workflows/code_check_cloud_storage.yml` runs it before clippy.

## Prior art

- [#7841](https://github.com/macro-inc/macro/pull/7841): Preceded the deployment failure involving the embedded Deno assets.
