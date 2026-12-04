---
pr: 11416
title: "fix(android-benchmark): choose a quiet channel target, fix the document prepare, measure readiness honestly"
date: 2026-11-19
area: "android-benchmark"
crates:
  - "web"
paths:
  - "apps/web/scripts/android-benchmark/README.md"
  - "apps/web/scripts/android-benchmark/compare.ts"
  - "apps/web/scripts/android-benchmark/comparison.test.ts"
  - "apps/web/scripts/android-benchmark/comparison.ts"
  - "apps/web/scripts/android-benchmark/harness.ts"
  - "apps/web/scripts/android-benchmark/measure.ts"
  - "apps/web/scripts/android-benchmark/run.ts"
  - "apps/web/scripts/android-benchmark/scenarios.ts"
  - "apps/web/scripts/android-benchmark/session.ts"
  - "apps/web/scripts/android-benchmark/targets.test.ts"
  - "apps/web/scripts/android-benchmark/targets.ts"
  - "apps/web/scripts/android-benchmark/visual.ts"
  - "docs/development/android.md"
severity: user-facing
source: enriched
---

# fix(android-benchmark): choose a quiet channel target, fix the document prepare, measure readiness honestly

[#11416](https://github.com/macro-inc/macro/pull/11416), merged 2026-11-19.

## Symptom

The Android benchmark missed channel and document steps and could report navigation
ready before the measured view had rendered.

## Root cause

It relied on one channel and only visible virtual rows, and used an outdated phone route
for Shared with me. The first timed switch could join boot, and notification readiness
stopped at its skeleton.

## Fix

`apps/web/scripts/android-benchmark/` chooses from quiet channel candidates, scrolls to
targets outside timed steps, and prepares documents through the Files sidebar. It waits
for boot and notification rows before measuring the relevant transitions and records
target identity for comparing runs.

## How it was found

_not recorded_

## Prevention

`apps/web/scripts/android-benchmark/targets.test.ts` and `comparison.test.ts` cover
target configuration and comparable results.

## Prior art

None found.
