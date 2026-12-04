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
source: backfilled
---

# fix(ci): launch the website build's Chromium without the dev shell's LD_LIBRARY_PATH

[#7333](https://github.com/macro-inc/macro/pull/7333), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `cargo test -p xtask_workflows` and `cargo x workflows --check` pass.
- Only the generated `run:` line changed in `deploy_website.yml`.
- The workflow only runs on `main` or by hand. To exercise it before merging, run `gh workflow run deploy_website.yml --ref synoet/fix-website-deploy-chromium -f environment=dev`. That deploys this branch, which is `main` plus this fix, to dev.

## Prior art

_not recorded_
