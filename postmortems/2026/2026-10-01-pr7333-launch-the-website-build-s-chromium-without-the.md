---
pr: 7333
title: "fix(ci): launch the website build's Chromium without the dev shell's LD_LIBRARY_PATH"
date: 2026-10-01
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy_website.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_website.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_website/test.rs"
severity: ci
source: enriched
---

# fix(ci): launch the website build's Chromium without the dev shell's LD_LIBRARY_PATH

[#7333](https://github.com/macro-inc/macro/pull/7333), merged 2026-10-01.

## Symptom

Deploy Website prerendered its pages but failed when the homepage hydration check launched Chromium.

## Root cause

The Nix dev shell reapplied `LD_LIBRARY_PATH` through `BASH_ENV`. Chromium then loaded Nix libraries requiring a newer system glibc.

## Fix

`deploy_website.rs` generates a build step that runs `env -u LD_LIBRARY_PATH bun run build`. Chromium inherits the runner's normal library resolution.

## How it was found

The first deployment after #7331 failed with a missing `GLIBC_ABI_GNU2_TLS` symbol.

## Prevention

`tooling/xtask/crates/xtask_workflows/src/workflows/deploy_website/test.rs` asserts the generated build command clears the library path.

## Prior art

- [#7331](https://github.com/macro-inc/macro/pull/7331): Preceded the failing website deployment.
