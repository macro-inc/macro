---
pr: 7338
title: "fix(ci): keep BASH_ENV from restoring LD_LIBRARY_PATH in the website build"
date: 2026-10-01
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy_website.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_website.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_website/test.rs"
severity: ci
source: backfilled
---

# fix(ci): keep BASH_ENV from restoring LD_LIBRARY_PATH in the website build

[#7338](https://github.com/macro-inc/macro/pull/7338), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- **Reproduced in an `oven/bun:1.3.13` container**, with a nested `bun run` script that prints `LD_LIBRARY_PATH`. With only `-u LD_LIBRARY_PATH`, the inner script still saw the value restored by `BASH_ENV`. Adding `-u BASH_ENV` left it empty.
- **Ran the workflow from this branch against dev:** [run 36931453766](https://github.com/macro-inc/macro/actions/runs/36931453766) passed every step.
  - Chromium launched, and the homepage checks passed at 1440×1000 and 390×844.
  - The SEO gate passed.
  - `pulumi up` replaced only the 6 sync/invalidation commands; the other 9 resources were unchanged.
  - dev.macro.com now serves this build, and `/demo` returns 200.
- `cargo test -p xtask_workflows` and `cargo x workflows --check` pass.

## Prior art

_not recorded_
