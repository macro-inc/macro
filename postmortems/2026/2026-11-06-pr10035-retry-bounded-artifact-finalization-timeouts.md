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
source: enriched
---

# fix(ci): retry bounded artifact finalization timeouts

[#10035](https://github.com/macro-inc/macro/pull/10035), merged 2026-11-06.

## Symptom

A transient artifact finalization timeout could block deployment after a successful build.

## Root cause

The Namespace upload was a single attempt, so the finalization error failed the handoff immediately.

## Fix

Use a shared bounded retry helper for the observed finalization timeout. Retry the same immutable archive at the same attempt destination and verify its checksum and size.

## How it was found

_not recorded_

## Prevention

Add retry policy coverage in `.github/scripts/upload-handoff-artifact.test.ts`.

## Prior art

None found.
