---
pr: 10498
title: "fix(ci): keep exporter runs green when a run can't be traced"
date: 2026-11-12
area: "ci"
crates: []
paths:
  - ".github/workflows/export-ci-telemetry.yml"
  - "infra/stacks/observability/README.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry_collect.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry_preflight.js"
severity: ci
source: enriched
---

# fix(ci): keep exporter runs green when a run can't be traced

[#10498](https://github.com/macro-inc/macro/pull/10498), merged 2026-11-12.

## Symptom

The CI telemetry exporter marked many runs failed even when it could still export job events.

## Root cause

The trace preflight interpreted reversed timestamps on skipped jobs as unfinished timing and threw. Attempts beyond the trace size limit also failed preflight.

## Fix

Return an untraced reason for attempts the trace action cannot represent, and keep their jobs available to the collector. Include the reason in the export line and retain failure on listing errors.

## How it was found

Sampled failed runs all stopped at the trace limits preflight, and replay tied many to GitHub's never-run job timestamps.

## Prevention

Add preflight and collector coverage in `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry.test.ts`.

## Prior art

- [#10482](https://github.com/macro-inc/macro/pull/10482): Reduced exporter starts for all-skipped runs, leaving failures in runs with a mixture of job outcomes.
