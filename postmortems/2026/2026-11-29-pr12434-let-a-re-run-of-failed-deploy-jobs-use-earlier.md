---
pr: 12434
title: "fix(ci): let a re-run of failed deploy jobs use earlier builds"
date: 2026-11-29
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy_all_services.yml"
  - ".github/workflows/reusable_deploy_service.yml"
  - "docs/development/infrastructure.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_all_services.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/reusable_deploy_service.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/download_handoff_artifacts.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps/test.rs"
severity: ci
source: backfilled
---

# fix(ci): let a re-run of failed deploy jobs use earlier builds

[#12434](https://github.com/macro-inc/macro/pull/12434), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

"Re-run failed jobs" on a Dev deploy could never succeed. Each build uploads its handoff tarball under its own attempt (`handoff/<run_id>-<run_attempt>/<service>/<file>`), but a re-run keeps the builds that passed on an earlier attempt, and the deploy jobs read only their own attempt's key. After a failed migration was fixed and the failed jobs were re-run, the migration passed and every service deploy then failed with `Failed: handoff/<run>-2/<service>/prebuilt-binaries.tar.gz not found in namespace "main"`. The only way out was re-running every job, which rebuilds everything.

## Fix

The deploy side looks from its own attempt back to the first and takes the newest upload:

```
deploy on attempt N:  try handoff/<run>-N/<svc>/<file>
                      not found -> try N-1 ... -> 1
                      any other error -> fail (no fallback)
                      none found -> fail: "re-run all jobs" (24h expiry)
```

Uploads stay attempt-scoped and immutable. The newest attempt wins: a build re-run on a later attempt replaces an earlier upload of the same service, including one that uploaded and then failed. Every attempt of a run builds the same commit.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
