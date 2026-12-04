---
pr: 9932
title: "fix(ci): fail a fork's CI gate when the fork changes CI workflows"
date: 2026-11-06
area: "ci"
crates: []
paths:
  - ".agents/skills/run-ci/SKILL.md"
  - ".github/workflows/ci-gate-fork.yml"
  - ".github/workflows/ci-gate-reminder.yml"
  - ".github/workflows/pr-ci.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ci_gate_fork.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.ts"
severity: ci
source: enriched
---

# fix(ci): fail a fork's CI gate when the fork changes CI workflows

[#9932](https://github.com/macro-inc/macro/pull/9932), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

The trusted fork gate relied on check conclusions from a run without first verifying the fork kept the repository's CI sources unchanged.

## Fix

The fork workflow compares the CI source trees with the merge base when requesting and reporting a run. It rejects changed trees and verifies the workflow path before reporting a result.

## How it was found

_not recorded_

## Prevention

`tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.test.ts` adds coverage for the fork CI source checks.

## Prior art

None found.
