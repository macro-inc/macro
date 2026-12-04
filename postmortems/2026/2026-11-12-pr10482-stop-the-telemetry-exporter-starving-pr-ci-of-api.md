---
pr: 10482
title: "fix(ci): stop the telemetry exporter starving PR CI of API calls"
date: 2026-11-12
area: "ci"
crates: []
paths:
  - ".github/workflows/export-ci-telemetry.yml"
  - "infra/stacks/observability/README.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/export_ci_telemetry.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/export_ci_telemetry/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry_collect.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry_preflight.js"
severity: ci
source: backfilled
---

# fix(ci): stop the telemetry exporter starving PR CI of API calls

[#10482](https://github.com/macro-inc/macro/pull/10482), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Every workflow's `GITHUB_TOKEN` in this repository draws on one budget of 5,000 REST calls an hour. On 2026-11-12 the CI telemetry exporter used nearly all of it, so PR CI's `Start` job failed with `POST /repos/.../statuses/<sha>: HTTP 403 "API rate limit exceeded for installation"`: 21 of 41 PR CI runs failed in the 15:00 UTC hour and 34 of 36 in the 16:00 hour.

The exporter ran on every completion of about 60 workflows. In the peak hour, 15:00 to 16:00 UTC, it ran 957 times:

- 356 runs exported seven PR bookkeeping workflows (labels, statuses, comments, text checks, preview cleanup). They run on most PR events.
- 455 runs exported other workflows' runs whose jobs were all skipped.
- Each run listed the same jobs twice (the preflight and the collector), and the completing run of a push listed its own jobs a third time.

## Fix

```text
workflow_run completed
  ├─ PR bookkeeping workflow ......... not observed: no exporter run
  ├─ conclusion == skipped ........... job `if`: no exporter run
  └─ preflight: GET /rate_limit (free)
       ├─ remaining < 40% of limit ... notice, write {jobs: null}, no calls
       └─ list jobs once → $RUNNER_TEMP/ci-telemetry-jobs.json
            ├─ collector: job/step events from the file;
            │   PR event: 1 call for the head's runs, and the completing run
            │   adds the other runs' jobs, PR, files, push time
            └─ trace step only when a job ran (2 calls)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry.test.ts`

## Prior art

_not recorded_
