---
pr: 9955
title: "fix(ci): say why the run-ci label can't start PR CI"
date: 2026-11-06
area: "ci"
crates: []
paths:
  - ".agents/skills/run-ci/SKILL.md"
  - ".github/workflows/ci-gate-fork.yml"
  - ".github/workflows/ci-gate-label.yml"
  - ".github/workflows/ci-gate-reminder.yml"
  - ".github/workflows/export-ci-telemetry.yml"
  - ".github/workflows/pr-ci.yml"
  - "docs/development/ci.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ci_gate_fork.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ci_gate_label.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/export_ci_telemetry.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.ts"
severity: ci
source: enriched
---

# fix(ci): say why the run-ci label can't start PR CI

[#9955](https://github.com/macro-inc/macro/pull/9955), merged 2026-11-06.

## Symptom

Adding the run-ci label could start nothing and provide no explanation for PRs with conflicts or old merge commits.

## Root cause

GitHub loads the pull-request workflow from the PR merge commit, which may be absent or lack `pr-ci.yml`.

## Fix

Add a label check using the base branch's workflow to inspect mergeability and workflow availability. Fail the CI gate with the reason and remove the label so it can be reapplied.

## How it was found

_not recorded_

## Prevention

Cover the label check in `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.test.ts`.

## Prior art

- [#9932](https://github.com/macro-inc/macro/pull/9932): previously added diagnostic CI gate handling for fork workflow changes.
