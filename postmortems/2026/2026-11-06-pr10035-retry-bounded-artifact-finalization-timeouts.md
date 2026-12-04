---
pr: 10035
title: "fix(ci): retry bounded artifact finalization timeouts"
date: 2026-11-06
area: "ci"
crates: []
paths:
  - ".github/scripts/upload-handoff-artifact.test.ts"
  - ".github/scripts/upload-handoff-artifact.ts"
  - ".github/workflows/deploy_all_services.yml"
  - ".github/workflows/reusable_deploy_service.yml"
  - "docs/development/infrastructure.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_all_services.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/reusable_deploy_service.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps.rs"
severity: ci
source: backfilled
---

# fix(ci): retry bounded artifact finalization timeouts

[#10035](https://github.com/macro-inc/macro/pull/10035), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

A transient Namespace artifact-finalization timeout fails the build handoff and blocks otherwise successful deployment builds. Track this delivery dependency in [the infrastructure task](https://macro.com/app/task/01a1b2f6-3459-7905-8ac9-f984c2165ace).

## Fix

Retry the same immutable archive at the same run-attempt destination only for the observed finalization `DeadlineExceeded` diagnostic. Namespace versions repeated uploads, so an ambiguous finalization can leave duplicate identical expiring versions; success still requires a zero CLI exit and matching local SHA-256/size.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `.github/scripts/upload-handoff-artifact.test.ts`

## Prior art

_not recorded_
