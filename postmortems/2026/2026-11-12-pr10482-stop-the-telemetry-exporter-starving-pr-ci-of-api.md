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
source: enriched
---

# fix(ci): stop the telemetry exporter starving PR CI of API calls

[#10482](https://github.com/macro-inc/macro/pull/10482), merged 2026-11-12.

## Symptom

PR CI Start jobs failed with a 403 installation rate-limit error when trying to post statuses.

## Root cause

The telemetry exporter consumed the shared API budget by running for bookkeeping and skipped workflows and listing the same jobs more than once.

## Fix

Narrow the observed workflow set in `export-ci-telemetry.yml` and its generator. Skip unneeded completions and reuse job data between the telemetry preflight and collector.

## How it was found

The PR body correlates API exhaustion with workflow completions and telemetry call counts.

## Prevention

No new regression test added.

## Prior art

None found.
