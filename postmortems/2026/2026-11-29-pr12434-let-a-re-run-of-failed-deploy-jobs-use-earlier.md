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
source: enriched
---

# fix(ci): let a re-run of failed deploy jobs use earlier builds

[#12434](https://github.com/macro-inc/macro/pull/12434), merged 2026-11-29.

## Symptom

Rerunning failed deploy jobs could fail to find handoff artifacts from builds that had already succeeded.

## Root cause

The deploy step searched only its own attempt's object key, while a failed-jobs rerun reuses builds from earlier attempts.

## Fix

The reusable handoff download searches backward from the current attempt and selects the newest available upload. Both single-service and deploy-all workflows use the shared step.

## How it was found

_not recorded_

## Prevention

`tooling/xtask/crates/xtask_workflows/src/workflows/steps/test.rs` covers the handoff downloader.

## Prior art

None found.
